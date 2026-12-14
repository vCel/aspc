# Security policy

aspc runs inside coding agents' hooks and in CI, so a way for an agent or a
change to get past its checks counts as a security problem. Examples include
editing a protected spec or settings file, approving its own `ask`, or slipping
a rule break past `aspc diff`.

## Reporting a vulnerability

Please don't open a public issue. Use GitHub's private vulnerability reporting
instead: on the repository's **Security** tab, choose **Report a
vulnerability**. Include the aspc version, a small `repo.aspc` and the steps to
reproduce it.

You'll get a reply as soon as the maintainer can look at it, and a fix will be
released before the details are made public.

## Supported versions

Fixes go into the latest release only.
