# Security

## Report a vulnerability

Please report it privately, not in a public issue: on GitHub, open the **Security** tab of this
repository and choose **Report a vulnerability**. If the button is not there, open an issue that
only asks for a private contact, without any detail of the problem.

Say what you found, the version and system, and the steps to see it. A paper or file that triggers
it helps; do not send one you may not share. QuodPaper is maintained by one person, so an answer can
take some days.

## Versions

Fixes go into the newest release. QuodPaper is in alpha; older releases are not patched.

## What counts

- A PDF, web page, model file or knowledge pack that runs code, reads or changes other files, or
  makes the app act as if you had asked it to.
- Paper text, notes or keys that leave the computer when Settings says they stay, or a request that
  is not in the network log.
- A model server's key found in a file, a log or an export.

The Windows installer is not code-signed yet, and SmartScreen warns about it. That is known. Compare
the file with `SHA256SUMS.txt` of the release.
