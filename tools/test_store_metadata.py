import copy
import gettext
import json
import pathlib
import re
import tempfile
import unittest
import unittest.mock
import urllib.error
import xml.etree.ElementTree as ET

from metainfo_translations import LANG, text_nodes, translate
from release_metadata import check_screenshots, generate, load_news, notes_markdown, open_url, release_element, version_order, VERSION, is_final


class StoreMetadataTests(unittest.TestCase):
    def test_list_entries_are_translated_without_localizing_the_list_container(self):
        root = ET.fromstring('<component><summary>Write</summary><description><p>Body</p><ul><li>Item</li></ul></description></component>')
        class Spanish(gettext.NullTranslations):
            def gettext(self, text):
                return {'Write': 'Escribe', 'Body': 'Texto', 'Item': 'Elemento'}[text]
        self.assertEqual([n.text for n in text_nodes(root)], ['Write', 'Body', 'Item'])
        translate(root, {'es': Spanish()})
        self.assertEqual(root.find('description/ul/li[@' + LANG + ']').text, 'Elemento')
        self.assertNotIn(LANG, root.find('description/ul').attrib)

    def test_generation_and_github_notes_share_reviewed_prose(self):
        entries = load_news()
        template = '<component><releases/></component>'
        output = generate(entries, template)
        self.assertEqual(output, generate(entries, output))
        xml = ET.fromstring(output)
        self.assertEqual(len(xml.findall('releases/release')), len(entries))
        notes = notes_markdown(entries[0])
        for language in ('en', 'es'):
            for text in entries[0][language]['highlights'] + entries[0][language]['limitations']:
                self.assertIn(text, notes)
                self.assertIn(text, ''.join(xml.find('releases/release').itertext()))

    def test_release_has_details_and_localized_paragraphs_and_items(self):
        entry = load_news()[0]
        release = release_element(entry)
        self.assertEqual(release.get('type'), 'development')
        self.assertEqual(release.find('url').text, entry['url'])
        self.assertTrue(release.findall('.//li[@' + LANG + '="es"]'))
        self.assertFalse(release.findall('.//ul[@' + LANG + ']'))

    def test_a_beta_comes_after_every_alpha(self):
        versions = ['0.1.0-alpha.49', '0.1.0-beta.1', '0.1.0-alpha.5', '0.1.0-beta.10', '0.1.0-beta.2']
        self.assertEqual(sorted(versions, key=version_order), [
            '0.1.0-alpha.5', '0.1.0-alpha.49', '0.1.0-beta.1', '0.1.0-beta.2', '0.1.0-beta.10'])
        older = '<component><releases><release version="0.1.0-alpha.5"/></releases></component>'
        found = ET.fromstring(generate(load_news(), older)).findall('releases/release')
        self.assertEqual(found[0].get('version'), load_news()[0]['version'])
        self.assertEqual(found[-1].get('version'), '0.1.0-alpha.5')

    def test_the_final_version_comes_after_its_candidates(self):
        versions = ['0.1.1', '0.1.0', '0.1.0-rc.2', '0.1.0-rc.1', '0.1.0-beta.12', '0.1.0-alpha.49']
        self.assertEqual(sorted(versions, key=version_order, reverse=True), versions)
        self.assertEqual([is_final(v) for v in versions], [True, True, False, False, False, False])
        for version in versions:
            entry = copy.deepcopy(load_news()[0])
            url = 'https://github.com/frandavid100/leaf/releases/tag/v' + version
            for kind in ('stable', 'development'):
                entry.update(version=version, url=url, type=kind)
                with self.subTest(version=version, kind=kind), tempfile.TemporaryDirectory() as temp:
                    file = pathlib.Path(temp) / 'news.json'
                    file.write_text(json.dumps({'releases': [entry]}))
                    if (kind == 'stable') == is_final(version):
                        self.assertEqual(load_news(file)[0]['version'], version)
                    else:
                        with self.assertRaises(ValueError):
                            load_news(file)

    def test_appstream_puts_the_final_version_first(self):
        older = '<component><releases><release version="0.1.0-alpha.5"/></releases></component>'
        final = dict(load_news()[0], version='0.1.0', type='stable')
        output = generate([final] + load_news(), older)
        self.assertEqual(output, generate([final] + load_news(), output))
        versions = [e.get('version') for e in ET.fromstring(output).findall('releases/release')]
        self.assertEqual((versions[0], versions[1], versions[-1]),
                         ('0.1.0', load_news()[0]['version'].replace('-', '~'), '0.1.0~alpha.5'))
        self.assertNotIn('~', generate(load_news(), older))

    def test_every_script_accepts_the_same_versions(self):
        root = pathlib.Path(__file__).resolve().parents[1]
        good = ['0.1.0-alpha.49', '0.1.0-beta.2', '0.1.0-rc.1', '0.1.0', '0.1.1', '0.1.10']
        bad = ['0.1.0-rc', '0.1.0-gamma.1', '0.1.1-rc.1', '0.1', '10.1.0']
        for version in good + bad:
            self.assertEqual(bool(re.fullmatch(VERSION, version)), version in good, version)
        found = 0
        for name, prefix, suffix in [
                ('packaging/ubuntu/build-deb.sh', '', ''), ('.github/workflows/ubuntu-deb.yml', 'v', ''),
                ('.github/workflows/arm64.yml', 'v', ''), ('.github/workflows/macos.yml', '', '-macos.1'),
                ('.github/workflows/windows.yml', '', '-windows.1'), ('tools/package_msix.ps1', '', '-windows.1'),
                ('.github/workflows/publish-windows.yml', '', '-windows.1')]:
            patterns = re.findall(r"\^v?0\\\.1\\\.[^ ']*\$", (root / name).read_text())
            self.assertTrue(patterns, name)
            for pattern in patterns:
                found += 1
                for version in good + bad:
                    with self.subTest(name=name, version=version):
                        self.assertEqual(bool(re.search(pattern, prefix + version + suffix)), version in good)
        self.assertEqual(found, 8)

    def test_the_store_numbers_grow(self):
        script = (pathlib.Path(__file__).parent / 'package_msix.ps1').read_text()
        pattern = re.search(r"-notmatch '([^']+)'", script)[1]
        base = {stage: int(number) for stage, number in re.findall(r"'(\w*)' = (\d+)", script)}
        numbers = []
        for version in ['0.1.0-alpha.49', '0.1.0-beta.2', '0.1.0-rc.1', '0.1.0-rc.2', '0.1.0', '0.1.1']:
            stage, number, sequence = re.search(pattern, version + '-windows.1').groups()
            numbers.append(base[stage or ''] + int(number) * 10 + int(sequence))
        self.assertEqual(numbers, [491, 10021, 20011, 20021, 30001, 30011])

    def test_empty_translation_and_wrong_release_url_are_rejected(self):
        for mutate in (lambda x: x['es'].update(highlights=['']), lambda x: x.update(url='https://example.org/wrong')):
            with self.subTest(mutate=mutate), tempfile.TemporaryDirectory() as temp:
                entry = copy.deepcopy(load_news()[0])
                mutate(entry)
                file = pathlib.Path(temp) / 'news.json'
                file.write_text(json.dumps({'releases': [entry]}))
                with self.assertRaises(ValueError):
                    load_news(file)

    def test_screenshot_must_be_immutable(self):
        for ref, valid in [('main', False), ('a' * 40, True), ('v0.1.0-alpha.35', True)]:
            xml = ET.fromstring(f'<component><screenshots><screenshot><image>https://raw.githubusercontent.com/frandavid100/leaf/{ref}/docs/screenshots/test.png</image></screenshot></screenshots></component>')
            if valid:
                check_screenshots(xml)
            else:
                with self.assertRaises(ValueError):
                    check_screenshots(xml)

    def test_a_busy_server_is_asked_again_but_a_missing_file_is_not(self):
        def refused(code):
            return urllib.error.HTTPError('https://example.org', code, '', {}, None)
        with unittest.mock.patch('release_metadata.time.sleep'), \
                unittest.mock.patch('urllib.request.urlopen') as opened:
            opened.side_effect = [refused(503), refused(503), 'picture']
            self.assertEqual(open_url('https://example.org'), 'picture')
            for code, tries in [(503, 5), (404, 1)]:
                opened.reset_mock()
                opened.side_effect = [refused(code)] * 5
                with self.assertRaises(urllib.error.HTTPError):
                    open_url('https://example.org')
                self.assertEqual(opened.call_count, tries)


if __name__ == '__main__':
    unittest.main()
