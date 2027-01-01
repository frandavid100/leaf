# Leaf in the Microsoft Store

The Store signs MSIX packages itself, free of charge, so Windows shows no reputation
warning. An MSI or EXE sent to the Store still needs a purchased certificate
([Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)).

## Package

[package_msix.ps1](../tools/package_msix.ps1) wraps the portable ZIP of an already
tested [Windows build](WINDOWS.md) without rebuilding it.
[test_msix.ps1](../tools/test_msix.ps1) installs the result with a throwaway
certificate. It runs Leaf's own checks inside the package, opens a document as Windows does,
types, waits for the recovery copy, saves through the Windows dialog and uninstalls.
The [workflow](../.github/workflows/microsoft-store.yml) also runs the Windows App
Certification Kit.

- `packaging/microsoft-store/identity.json` holds the values of **Product identity** in
  Partner Center. They are public and must match exactly. "Leaf" was taken in the Store, so
  the program is listed there as "Leaf Documents".
- Store versions are four numbers that always grow: alpha.49-windows.1 is 1.0.491.0 and
  beta.1-windows.1 is 1.0.10011.0. Release candidates add 20000 and final versions 30000, so 0.1.0
  is 1.0.30001.0 and 0.1.1 is 1.0.30011.0. Version 0.2 will need its own rule.
- Preferences and recovery copies are kept in the private folder of the package
  (`%LOCALAPPDATA%\Packages\…\LocalCache`). Windows deletes them when Leaf is
  uninstalled. Downloaded fonts stay where the system font viewer can open them. Documents are never moved or deleted.
- The certification kit warns about references to other programs (GTK contains them; it only
  matters in Windows S mode) and about DPI awareness, which GTK sets itself.

## Updates

Run the workflow on main with the `run_id` of the new Windows build and `send`. When every check
passes, [send_to_store.py](../tools/send_to_store.py) sends the package to certification and the
Store publishes it when Microsoft approves it. Without `run_id` it only checks the access.

- Write "What's new in this version" in `packaging/microsoft-store/news.json` first.
  Everything else in the listing stays as it is.
- It stops if an update is already in progress. An update started this way must not be edited in
  Partner Center: delete it there and send it again.
- The secrets `AZURE_AD_TENANT_ID`, `AZURE_AD_APPLICATION_CLIENT_ID` and
  `AZURE_AD_APPLICATION_SECRET` belong to the application "GitHub Leaf Store", with the role
  Manager (Windows) in Partner Center. The last one expires: create another key there.

## First submission

- **Reason for `runFullTrust`**: "Leaf is a desktop word processor built with GTK. It is a
  Win32 program and needs full trust to run and to open and save the documents the user chooses."
- **Privacy policy**: [PRIVACY.md](PRIVACY.md). It is required even though Leaf collects nothing.
- **Licence**: GPL-3.0-or-later. Enter the address of [LICENSE](../LICENSE) as the additional
  licence terms, so that it applies instead of Microsoft's standard terms.
- **Support contact**: https://github.com/frandavid100/leaf/issues
- **Category**: Productivity. **Price**: free.
- Say in the description that it is a test version while it is one. The Store has no
  separate label for it, and its policies ask for a complete and stable program.
