#!/usr/bin/env python3
"""Send a tested MSIX to the Microsoft Store as an update of the published app.

    send_to_store.py check            sign in and show the state of the app; changes nothing
    send_to_store.py send FOLDER      send the package that package_msix.ps1 left in FOLDER

Only the package and "What's new in this version" change: the rest of the listing is sent
back as the Store gave it. Needs AZURE_AD_TENANT_ID, AZURE_AD_APPLICATION_CLIENT_ID and
AZURE_AD_APPLICATION_SECRET. API: https://learn.microsoft.com/windows/uwp/monetize/manage-app-submissions
"""
import json
import os
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

STORE_ID = '9NKRB194FR16'
SOURCE = Path(__file__).resolve().parent.parent / 'packaging/microsoft-store'
API = f'https://manage.devcenter.microsoft.com/v1.0/my/applications/{STORE_ID}'
FAILED = {'CommitFailed', 'PreProcessingFailed', 'CertificationFailed', 'PublishFailed', 'ReleaseFailed', 'Canceled'}


def request(method, url, data=None, headers=None):
    call = urllib.request.Request(url, data=data, method=method, headers=headers or {})
    try:
        with urllib.request.urlopen(call, timeout=600) as answer:
            body = answer.read()
    except urllib.error.HTTPError as error:
        # The address of an upload carries its own key: show only the server and the answer.
        sys.exit(f'{method} {urllib.parse.urlsplit(url).netloc}: {error.code} {error.read().decode(errors="replace")[:1500]}')
    return json.loads(body) if body.strip().startswith(b'{') else {}


def sign_in():
    names = 'AZURE_AD_TENANT_ID', 'AZURE_AD_APPLICATION_CLIENT_ID', 'AZURE_AD_APPLICATION_SECRET'
    values = [os.environ.get(name, '').strip() for name in names]
    if not all(values):
        sys.exit('Missing secrets: ' + ', '.join(name for name, value in zip(names, values) if not value))
    form = urllib.parse.urlencode({
        'grant_type': 'client_credentials', 'client_id': values[1], 'client_secret': values[2],
        'scope': 'https://manage.devcenter.microsoft.com/.default'})
    token = request('POST', f'https://login.microsoftonline.com/{values[0]}/oauth2/v2.0/token', form.encode())
    headers = {'Authorization': 'Bearer ' + token['access_token'], 'Content-Type': 'application/json'}

    def store(method, path='', body=None):
        # An empty body still needs its length.
        data = json.dumps(body).encode() if body is not None else b'' if method == 'POST' else None
        return request(method, API + path, data, headers)
    return store


def show(submission):
    print(f"Submission {submission['id']}: {submission.get('status')}")
    print(f"  price {submission.get('pricing', {}).get('priceId')}, visibility {submission.get('visibility')}, "
          f"publishes {submission.get('targetPublishMode')}")
    for package in submission.get('applicationPackages', []):
        print(f"  package {package.get('fileName')} {package.get('version')} {package.get('fileStatus')}")
    for language, listing in submission.get('listings', {}).items():
        base = listing['baseListing']
        print(f"  {language}: {base.get('title')}, {len(base.get('images') or [])} images, "
              f"news: {(base.get('releaseNotes') or 'none')[:70]!r}")


def update(submission, package, notes):
    """Change only the packages and the news of a submission copied from the published one."""
    if submission.get('pricing', {}).get('priceId') != 'Free':
        raise ValueError('The Store did not give back the price as Free')
    for old in submission['applicationPackages']:
        old['fileStatus'] = 'PendingDelete'
    submission['applicationPackages'].append({
        'fileName': package, 'fileStatus': 'PendingUpload',
        'minimumDirectXVersion': 'None', 'minimumSystemRam': 'None'})
    for language, listing in submission['listings'].items():
        listing['baseListing']['releaseNotes'] = notes[language.split('-')[0].lower()]
    return submission


def number(version):
    return tuple(int(part) for part in version.split('.'))


def send(store, folder):
    package = json.loads((folder / 'package.json').read_text(encoding='utf-8-sig'))
    notes = json.loads((SOURCE / 'news.json').read_text(encoding='utf-8'))
    if package['leaf'].split('-windows.')[0] != notes['version']:
        sys.exit(f"news.json is about {notes['version']}, not {package['leaf']}")
    app = store('GET')
    if app.get('pendingApplicationSubmission'):
        sys.exit('There is already an update in progress: finish or delete it in Partner Center first')
    published = store('GET', f"/submissions/{app['lastPublishedApplicationSubmission']['id']}")
    show(published)
    for old in published['applicationPackages']:
        if number(package['version']) <= number(old['version']):
            sys.exit(f"The Store already has {old['version']}")

    draft = store('POST', '/submissions')
    path = f"/submissions/{draft['id']}"
    try:
        upload = draft['fileUploadUrl'].replace('+', '%2B')
        print(f'::add-mask::{upload}')
        store('PUT', path, update(draft, package['file'], notes))
        with tempfile.TemporaryDirectory() as work:
            bundle = Path(work, 'package.zip')
            with zipfile.ZipFile(bundle, 'w', zipfile.ZIP_STORED) as archive:
                archive.write(folder / package['file'], package['file'])
            request('PUT', upload, bundle.read_bytes(), {'x-ms-blob-type': 'BlockBlob', 'Content-Type': 'application/zip'})
        show(store('GET', path))
    except BaseException:
        print('Not sent: deleting the draft')
        store('DELETE', path)
        raise
    store('POST', path + '/commit')
    for _ in range(40):
        time.sleep(30)
        state = store('GET', path + '/status')
        details = state.get('statusDetails') or {}
        print(state['status'], json.dumps({key: details[key] for key in ('errors', 'warnings') if details.get(key)}))
        if state['status'] in FAILED:
            sys.exit('The Store did not accept the update')
        if state['status'] not in ('PendingCommit', 'CommitStarted'):
            print(f"STORE_UPDATE_SENT {package['leaf']} as {package['version']}")
            return
    sys.exit('The Store is still processing the update: look in Partner Center')


def main():
    if sys.argv[1:] == ['check']:
        store = sign_in()
        app = store('GET')
        print(f"{app['primaryName']} ({app['packageIdentityName']})")
        for key in 'lastPublishedApplicationSubmission', 'pendingApplicationSubmission':
            if app.get(key):
                show(store('GET', f"/submissions/{app[key]['id']}"))
        print('STORE_ACCESS_OK')
    elif len(sys.argv) == 3 and sys.argv[1] == 'send':
        send(sign_in(), Path(sys.argv[2]))
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
