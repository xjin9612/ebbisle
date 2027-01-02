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

ebbisle rests as a thin line at the top of the screen and opens when you point at it.

- **Usage**: what is left of your Claude, Codex and Antigravity limits, when they reset or run out, and which one to use now
- **Work**: which agents are waiting for you, running, stopped with an error or just done. Click one to go to its terminal tab, or [answer](#approving-on-the-island) Claude Code's permission prompts and questions right there
- **Launch**: pick up the last session of a recent project, start a new one, or run your own shortcuts
- **Trend, Hours, System**: what you used each day, when your agents worked, and CPU, memory, GPU, WSL, Docker and ports

The pet below the island acts out what your agents are doing. Turn it off, or import your own or a Codex [pet](docs/pets.md) (Traditional Chinese).

<p align="center"><img src="docs/screenshots/en/demo.gif" width="620" alt="The island shows a permission prompt from Claude Code. After Allow once it opens and goes through the usage, work, launch and trend pages"></p>

## Install

You need Windows 11 and WSL with Python 3.10 or later. Windows 10 works too, but without the blur behind the glass.

1. Download the zip from the [latest release](https://github.com/xjin9612/ebbisle/releases/latest), unpack it and run `ebbisle.exe`. It isn't signed, so SmartScreen shows a warning.
2. Point at the island at the top of the screen and click Install. Once you agree to the changes it lists, it puts the collector into WSL, adds its hooks to the tools you have, and a status line to Claude Code.
3. If you use Codex, open it, run `/hooks` once and trust the new hooks.

For a tool you install later, use it once, then click Check and Fix on the settings page. Starting with Windows and the language are on that page too. To install with a command instead, see the [collector's guide](collector/README.md#手動安裝) (Traditional Chinese).

### Update

The island tells you when there is a new version. Click Update on the usage page to download and verify it. If the new version doesn't start, the one you had comes back. Your settings, accounts and pets stay.

When an update changes the hooks, run `/hooks` in Codex again; the usage page tells you when. Until you trust them, Codex does not run them.

### Remove

At the bottom of General on the settings page, click Remove next to Uninstall ebbisle, and choose whether to delete your settings, accounts, history, and imported pets and treat images too. It takes out what was added to your tools' settings files, the program in WSL, and starting with Windows. Then delete `ebbisle.exe`.

If the island does not open, run this in WSL, and once it succeeds delete `%LOCALAPPDATA%\ebbisle` and `ebbisle.exe`. To keep your settings and history, leave out `--purge` and keep that folder.

```bash
cd ~/.local/share/ebbisle && python3 -m ebbisle uninstall --purge
```

If a settings file cannot be changed, the program and the history are not deleted. Fix it and try again. If ebbisle started with Windows, run `reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v ebbisle /f` in PowerShell. The backups made before the first change, `*.ebbisle.bak`, stay.

## Several accounts, and tools on Windows

By default ebbisle watches one account of each tool in WSL. To add another account, or a tool installed on Windows, use Accounts on the settings page, or see the [collector's guide](collector/README.md#帳號與工具位置) (Traditional Chinese). Each account needs its own settings folder, and you have to log in there once. The collector always runs in WSL, so the hooks of a tool on Windows start it.

## Using the island

- **The line** is as long as what is left of your tightest limit, and turns orange when it is running out.
- **Go to a terminal**: click a job with “›” on the Work page, or Switch to it on an alert.
- **Alerts** come when an agent is waiting for you or stopped with an error, when a job that ran for at least a minute is done, at 20% and 5% left, and when a limit that was running out has reset. You also hear when a weekly limit with much left is about to reset.
- **Hide**: click the tray icon and choose Hide island. Click the icon or run the program again to bring it back. No alerts pop up while it is hidden. It also hides while the window you are using is full-screen on the same monitor, and comes back when you switch to another one.
- **Do not disturb**: turn it on from the tray icon, or set daily hours on the settings page. Permission prompts don't pop up either, and what you missed is listed once at the end.
- **Usage** is checked every 5 minutes, or about every 30 while no agent is working. These checks don't start WSL. While it is off you see the last numbers and their age; Refresh starts it.

The [user guide](docs/usage.md) (Traditional Chinese) has the rest, and how the numbers are worked out.

## Approving on the island

When Claude Code in WSL asks for permission, the island shows the command or edit, and you can't allow one too long to show in full. The terminal asks too, and the first answer wins. You can turn this off on the settings page.

- **Allow once** and **Deny** are for this time only.
- **Always allow** adds the rules Claude Code itself suggests. The island shows them and where they are saved, mostly `.claude/settings.local.json` in the project; delete them there to take them back. When they last only for this session, the button is **Allow this session**. You have 3 seconds to cancel either.
- **Multiple-choice questions**: pick an answer to each and click Send. To type your own, choose Other in the terminal.

Codex in WSL works too, without Always allow. It is off by default: Codex asks in the terminal only after the island is done, up to 20 seconds late if you don't answer.

For the details, such as when the tools don't wait for the island, see the [user guide](docs/usage.md#在小島上核准) (Traditional Chinese).

## Settings

Change the common ones on the settings page, and the others in `%LOCALAPPDATA%\ebbisle\settings.json`. Guide on the settings page explains each one with examples to copy; there is also a [full list](docs/settings.md) (Traditional Chinese). If the file has a mistake, the island tells you the line and keeps the last correct settings. Until you fix it, changes on the settings page aren't saved to the file.

These go in the file, and run commands of yours. The links are in Traditional Chinese:

- `away`: when you leave the PC, hands alerts to your command in WSL, for example to [send them to Telegram](docs/settings.md#離開時的通知).
- `limits_command`: looks up [limits](docs/settings.md#額外的額度) the official tools don't report, such as Claude's weekly limit for one model.
- `shortcuts` and `launch.terminal`: [your own buttons](docs/settings.md#開工), and opening tabs in another terminal.

The settings page can also [export, import and reset](docs/settings.md#匯出匯入恢復預設). An export has your commands in it, so check it before you share it.

## If something goes wrong

Click Check under General on the settings page. It looks at WSL, the collector and every account, says what to do about each problem, and Fix takes care of what it can.

To report a problem, click Open log and attach that file. It does not record conversations or tokens on purpose, but has paths, names and error messages of other programs, so read it before you share it. The records are mostly in Traditional Chinese. If the island doesn't open, look at `%LOCALAPPDATA%\ebbisle\ebbisle.log`.

## Privacy and security

ebbisle has no telemetry and never reads your login tokens.

- The island connects only to GitHub: once a day to look for a new version, and when you click Update. It sends nothing about you, though GitHub sees your IP address. You can turn the check off on the settings page.
- The numbers come from the official tools and from files on your computer. The collector reads the tools' session records, but keeps only limits, project folders, and the ids and names of sessions.
- The hooks save only the tool, the account, the full path of the project folder, the id and name of the session, the state, the kind of error, the time and the terminal tab. Session names can hint at what you are doing.
- A command, edit or question waiting for your answer is kept on your computer and deleted once the hook is done.
- Everything stays on your computer, unless you set `away.command`: the alerts it gets can name accounts, projects and sessions. Where `limits_command` connects is up to your command too.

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
