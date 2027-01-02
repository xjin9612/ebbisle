# Changelog

All notable changes to ebbisle are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project follows [Semantic Versioning](https://semver.org/).

## [1.0.0] - 2027-01-02

First release.

### Usage
- What is left of the 5-hour and weekly limits of Claude, Codex and Antigravity, when they reset, when you will run out at the current pace, and which one to use now
- Several accounts of the same tool, and tools installed on Windows
- Limits the official tools don't report, such as the weekly limit of one model, from a command of your choice in WSL: set `limits_command`
- Trend page: how much of the weekly limits you used on each of the last 7 or 30 days, and how that compares with the week before
- Hours page: a heat map of when your agents worked in the last 7 days, and the projects they worked on
- Usage is checked every 5 minutes, and every 30 while no agent is working. Both can be changed

### Agents
- Work page: which agents are waiting for you, running or done, listed by session name
- Click a job, or the button on its alert, to go to its terminal tab. Works with the tabs of Windows Terminal and WezTerm, and with tmux and GNU screen inside them
- Answer Claude Code's permission prompts on the island: allow once, always allow, or deny. The terminal keeps working too
- Answer Claude Code's multiple-choice questions on the island
- Answer Codex's approval prompts on the island: allow or deny. Off by default, because Codex only asks in the terminal after the island has had 20 seconds
- Launch page: continue the last session of a recent project in WSL or a Windows folder, start a new one in a new terminal tab, and run your own shortcuts

### Alerts
- When a limit is nearly used up or has reset, when a weekly limit is about to go to waste, and when an agent needs you, stops with an error or is done
- They can go to a command of your choice while you are away
- Do not disturb: until you turn it off, or at set hours every day. What you missed is listed together when it ends, what needs you first

### Island
- Dark glass, light glass, liquid glass and solid black; a thin line or a pill at rest
- On the screen of your choice or the one with the mouse, on the left, in the middle or on the right
- Motion can be off, calm, standard or lively, or tuned part by part under `motion` in `settings.json`
- System page: CPU, memory, GPU, WSL, Docker and the ports in use, which can be searched by number or app
- In Traditional Chinese and English, following the language of Windows until you pick one
- A guide to the settings file, with examples you can copy. A mistake in the file is reported with its line
- Export your settings to one zip, import them on another computer, or go back to the defaults

### Pet
- A pet hangs below the island and acts out 14 states, such as work running, an agent waiting for you, or a limit that has reset. Import your own from the settings page; Codex pets work as they are
- Point at the pet and the cursor turns into its treat; click to feed it. Can be turned off to let clicks through

### Setup
- Install button: the island puts its own part into WSL and sets up the hooks after telling you what it will change.
- Uninstall button: takes out the hooks, the part in WSL and starting with Windows, and asks whether to delete your settings and history too. If the part in WSL is deleted by hand, your agents keep working
- Tells you when there is a new version and updates after you click. If the new version does not start, the old one comes back
- Check button: shows whether WSL, the collector, and the usage and alerts of each account work, and what to do about what does not
- Open log puts the latest records of the island and the collector in one file, without conversations or what other programs said
