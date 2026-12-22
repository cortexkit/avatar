# Security policy

## Reporting a vulnerability

Report vulnerabilities privately through GitHub's private vulnerability
reporting: open the repository's **Security** tab and choose **Report a
vulnerability** (<https://github.com/cortexkit/avatar/security/advisories/new>).
Please do not open a public issue, pull request or discussion for a suspected
vulnerability.

Include the commit or release it affects and the steps that reproduce it. For
a drawing problem, the genome bytes, type, version, mood and size are enough.

## What counts

Avatar is a library that draws a picture from stored bytes. It has no
network access, stores nothing and handles no keys or passwords. The bytes may
come from another computer, so an app must be able to pass any genome, type
and version to it safely. Please report:

- a genome, type, version, mood or size that crashes the library, reads or
  writes memory it should not, or takes unbounded time or memory;
- a render tree in JSON that does the same to the Swift or TypeScript decoder;
- a problem in the C boundaries (`crates/avatar-ffi`, `crates/avatar-3d-ffi`)
  that a caller following the header can run into;
- a published crate or a prebuilt library in this repository that does not
  match its source.

A creature that looks wrong is a normal bug: please open an issue for it.

## Supported versions

Fixes go into the newest release of each crate and into `master`.
