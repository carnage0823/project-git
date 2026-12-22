# Installing

| System | Files | State |
| --- | --- | --- |
| macOS | `.dmg` | Built on a real Mac |
| Windows | `.exe`, `.msi` | Set up, but never built or tried yet |
| Linux | `.deb`, `.rpm`, `.AppImage` | Set up, but never built or tried yet |

`.github/workflows/release.yml` builds all three. It has not run, because the project isn't on
GitHub yet. An installer made on a Mac fits that Mac's processor only.

You also need [Git](https://git-scm.com/downloads) 2.38 or newer. The app says so if it is missing.

## The app isn't signed yet

Systems warn about apps whose maker hasn't paid for a signing certificate. Only continue if you got
the file from the project itself.

- **macOS:** open the app once, then go to System Settings, Privacy & Security, and choose
  **Open Anyway**.
- **Windows:** choose **More info**, then **Run anyway**.
- **Linux:** make the `.AppImage` executable in its file properties.

Signing needs a paid Apple Developer account and a Windows certificate. Until then, publish a
checksum next to each download.

## Where the app keeps its things

Accounts and AI keys (without the secrets themselves), folder labels, the undo list and the practice project are in the app's
data folder:

- macOS: `~/Library/Application Support/app.branchboard.desktop`
- Windows: `%APPDATA%\app.branchboard.desktop`
- Linux: `~/.local/share/app.branchboard.desktop`

Tokens and AI keys are in the system keychain. Safety copies are inside each project's own `.git` folder.
