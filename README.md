<p align="center">
  <img src="assets/icon.svg" width="128" height="128" alt="ebbisle">
</p>

<h1 align="center">ebbisle</h1>

<p align="center"><strong>What's left of your AI limits, and which agent is waiting for you. At the top of your Windows screen.</strong></p>

<p align="center">English | <a href="README.zh-TW.md">繁體中文</a></p>

<p align="center">
  <a href="https://github.com/xjin9612/ebbisle/releases/latest"><img src="https://img.shields.io/github/v/release/xjin9612/ebbisle" alt="Latest release"></a>
  <a href="https://github.com/xjin9612/ebbisle/actions/workflows/ci.yml"><img src="https://github.com/xjin9612/ebbisle/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT"></a>
</p>

ebbisle rests as a thin line at the top of the screen and opens when you point at it. It has seven pages:

- **Usage**: what is left of your Claude, Codex and Antigravity limits, when they reset or run out, and which one to use now
- **Work**: which agents are waiting for you, running or just done. Click one to go to its terminal tab, or answer Claude Code's permission prompts and questions right there
- **Launch**: pick up the last session of a recent project, start a new one, or run your own shortcuts
- **Trend**: how much of the weekly limits you used each day, compared with the week before, and what went unused
- **Hours**: when your agents worked, and on which projects
- **System**: CPU, memory, GPU, WSL, Docker and the ports in use
- **Settings**: general, appearance, alerts and accounts

A pet below the island acts out what your agents are doing. Turn it off, or import your own or a Codex pet: see [pets](docs/pets.md) (Traditional Chinese).

![The pages](docs/screenshots/pages.png)

## Install

You need Windows 11 and WSL with Python 3.10 or later. Windows 10 works too, but without the blur behind the glass.

1. Download the zip from the [latest release](https://github.com/xjin9612/ebbisle/releases/latest), unpack it and run `ebbisle.exe`. It isn't signed, so SmartScreen shows a warning.
2. Point at the island at the top of the screen and click Install. Once you agree to the changes it lists, it puts the collector in `~/.local/share/ebbisle` in WSL, and adds its hooks to the tools you have, and a status line to Claude Code. For a tool you install later, use it once, then click Check and Fix on the settings page.
3. If you use Codex, open it, run `/hooks` once and trust the new hooks.
4. To start it with Windows, turn on Start with Windows on the settings page. If you move the folder later, open the island once and the setting follows.

The interface is in Traditional Chinese or English, depending on Windows. Change it on the settings page.

Instead of the button, you can open PowerShell in the unpacked folder and run:

```powershell
wsl sh -c "python3 collector/ebbisle/install.py ~/.local/share/ebbisle collector && cd ~/.local/share/ebbisle && python3 -m ebbisle"
```

### Update

The island asks GitHub once a day and tells you when there is a new version. Nothing is installed until you click Update on the usage page. It then downloads the new version, compares it with the fingerprint GitHub published, and starts it. Only when that works does it replace your `ebbisle.exe` and update the part in WSL; otherwise the one you had comes back.

- To do it yourself: quit the island, unpack the new zip, run the new `ebbisle.exe`, and click Update when the usage page says the part in WSL is older.
- When an update changes the hooks, run `/hooks` in Codex once to trust them again. Until you do, Codex does not run them. The usage page tells you when.
- Your settings, accounts and imported pets stay. If you added or changed files in the collector's folder and an update has to overwrite one, yours is moved to `replaced-1` (or the next free number) there, and the island tells you.

### Remove

Click Uninstall at the bottom of the settings page. It takes out what was added to your tools' settings files, the program in WSL, and starting with Windows, and asks whether to delete your settings, accounts and history too. Then delete `ebbisle.exe`.

If the island does not open, run this in WSL, then delete `%LOCALAPPDATA%\ebbisle` and `ebbisle.exe`:

```bash
cd ~/.local/share/ebbisle && python3 -m ebbisle uninstall --purge
```

- Leave out `--purge` to keep your settings, accounts and history, which are in `~/.local/state/ebbisle`.
- If one of the settings files cannot be changed, nothing is deleted. Fix it and try again.
- Your tools' settings files were backed up as `*.ebbisle.bak` before ebbisle first changed them. The backups stay.

## Several accounts, and tools on Windows

By default ebbisle watches one account of each tool in WSL. To add a second Claude account, or a tool installed on Windows, use Accounts on the settings page, or see the [collector's guide](collector/README.md#帳號與工具位置) (Traditional Chinese). The collector itself always runs in WSL.

- Each account needs its own settings folder, and you have to log in there once.
- The hooks of a tool on Windows start WSL if it isn't running.

## Using the island

- **Open it**: point at the line. When an agent has just started waiting for you, it opens on the Work page.
- **Go to a terminal**: click a job with “›” on the Work page, or Switch to it on an alert.
- **Answer a prompt**: see [Approving on the island](#approving-on-the-island).
- **Hide or quit**: click the tray icon. Running the program again brings a hidden island back. While it is hidden, no alerts pop up; bringing it back lists the work you still have to look at. Away notifications are still sent.
- **Do not disturb**: turn it on from the tray icon, or set daily hours under Alerts on the settings page. No alerts pop up, not even permission prompts, and no away notifications are sent. What you missed is listed once at the end.
- **Change its place or look**: under Appearance on the settings page.

The island hides while the window you are using is in full screen on the same monitor, and shows the alerts afterwards. The [user guide](docs/usage.md) (Traditional Chinese) has the rest.

## How it behaves

- The line is as long as what is left of your tightest limit. It turns orange at 20% or less, or at 50% or less when you will run out before the reset.
- Usage is checked every 5 minutes, or about every 30 while no agent is working. These checks don't start WSL. If it isn't running, you see the last numbers with their age; Refresh starts it.
- You get an alert at 20% left (you can change this) and at 5%, when a limit that was at 20% or less has reset, and when a weekly limit resets within 24 hours with 30% or more unused.
- You get one right away when an agent is waiting for you or stopped with an error, and when a job that ran for at least a minute is done.

## Approving on the island

When Claude Code in WSL asks for permission, the island shows the full command or edit. The terminal asks too, and the first answer wins.

- **Allow once** and **Deny** are for this time only.
- **Always allow** adds the rules Claude Code itself suggests. The island shows them and where they apply; most are saved in `.claude/settings.local.json` in the project, and deleting them there takes them back. When they last only for this session, the button is **Allow this session**. You have 3 seconds to cancel either.
- Above 20,000 characters the island cannot show everything, so you can only deny it or allow it in the terminal.
- **Multiple-choice questions**: pick an answer to each and click Send. To type your own, choose Other in the terminal.

You can turn this off on the settings page.

Codex in WSL works too, without Always allow. It only asks in the terminal once the island is done, so this is off until you turn it on. If you don't answer on the island, the terminal asks up to 20 seconds late; Switch to it makes it ask at once. It doesn't wait while the island is closed or hidden, in do not disturb or full screen, or while the PC is locked.

For the details, see the [user guide](docs/usage.md#在小島上核准) (Traditional Chinese).

## Settings

Change the common ones on the settings page, and the others in `%LOCALAPPDATA%\ebbisle\settings.json`. Guide on that page explains them all, with examples you can copy; there is also a [full list](docs/settings.md) (Traditional Chinese). If the file has a mistake, the island tells you the line and keeps the last correct settings. Until you fix it, changes on the settings page aren't saved to the file.

These go in the file, and run commands of yours:

- `away`: when you leave the PC, hands alerts to your command in WSL on standard input, for example to send them to Telegram. Set `"on": true` and `command`. Nothing is sent while WSL isn't running.
- `limits_command`: looks up limits the official tools don't report, such as Claude's weekly limit for Fable alone. See [the format](docs/settings.md#額外的額度) (Traditional Chinese).
- `shortcuts` and `launch.terminal`: your own buttons, and opening tabs in another terminal.

The settings page can also export, import and reset. An export leaves out your accounts but has your commands, so check it before you share it. An import lists any commands first and lets you decide. Before an import or a reset, your settings are kept in `settings.before.json`; import it to get them back. If the file had a mistake, fix that in the copy first. Pictures are not backed up: an imported pet replaces the one with the same id, and an imported treat image replaces yours.

Speed and bounce of the animations can be tuned too: see [motion](docs/motion.md) (Traditional Chinese).

## If something goes wrong

When numbers or alerts don't show up, click Check under General on the settings page. It looks at WSL (starting it if it is off), the collector and every account, and says what to do about each problem. It also refreshes your usage, but changes no settings. Only after you click Fix and agree does it reinstall the collector and put missing settings back.

To report a problem, click Open log in the same place and attach that file. It has no conversations and no tokens, but check it first for paths or names you don't want to share. The records are mostly in Traditional Chinese. If the island doesn't open, look at `%LOCALAPPDATA%\ebbisle\ebbisle.log`.

## Privacy and security

ebbisle has no telemetry and never reads your login tokens.

- The island connects only to GitHub: once a day it asks for the latest version number (again after 6 hours if that fails), and it downloads an update when you click Update. It sends nothing about you, though GitHub sees your IP address. Turn off Tell me about new versions on the settings page to stop the automatic check.
- The numbers come from the official tools (`codex app-server`, `agy usage`) and from files on your computer. The collector also reads the tools' session records, but keeps only limits, project folders, and the ids and names of sessions, not the conversations.
- The hooks save only the tool, the account, the full path of the project folder, the id and name of the session, the state, the kind of error, the time and the terminal tab, not what you write. Session names are the ones you gave or the tools made up, and can hint at the topic.
- While Claude Code or Codex waits for your answer, the command, edit or question is kept on your computer. It is deleted once the hook is done, which can be after the command has finished if you answered in the terminal. If WSL is shut down before that, it is deleted the next time the island reads from WSL.
- What `limits_command` reads and where it connects is up to your command.
- Everything ebbisle saves stays on your computer, unless you set `away.command`: it gets the text of the alerts, which can name accounts, projects and sessions.

## Known limitations

- Claude's numbers change only after you use Claude Code or the Claude desktop app on this PC. What you use on another computer shows up after the next use here.
- Antigravity has no event for “waiting for approval”. ebbisle shows when it is running and when it is done, but you cannot approve it on the island. Its usage needs Antigravity CLI 1.5.22 or later.
- Claude Code's plans and sandbox network prompts have to be answered in the terminal. `claude -p` and the SDK don't wait for the island.
- Claude Code 2.1.335 or later is best. Older versions don't tell when you press Esc, so a stopped job stays listed for a while.
- In terminals other than Windows Terminal and WezTerm, only the tab that is showing can be found.

## Development

See the [development guide](docs/DEVELOPMENT.md) (Traditional Chinese) for building, testing and the architecture. Adding a provider or a terminal mostly takes one new file.

## License

[MIT](LICENSE). See [THIRD_PARTY.md](THIRD_PARTY.md) for the projects it builds on.
