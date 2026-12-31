# Security policy

Only the latest release receives security fixes.

Report privately through [GitHub's private vulnerability reporting](https://github.com/xjin9612/ebbisle/security/advisories/new). Do not open a public issue. Chinese and English are both fine.

In scope: anything that lets a website, a repository you open or another local user run code through ebbisle or its hooks, read your credentials, answer a permission prompt for you, or damage the settings files that `ebbisle setup` edits.

ebbisle never reads the login tokens of Claude, Codex or Antigravity. The only network access of its own is to GitHub, to look up and download new versions; updates are checked against the SHA-256 that GitHub publishes, and are only installed after you click. Usage comes from the official command-line tools and from files they leave on your computer.
