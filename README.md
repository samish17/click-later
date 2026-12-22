# Click Later

A simple desktop app that opens your files for you at the date and time you choose.

Pick a file, pick a day and time, and leave the app running. When the time comes, Click Later opens the file, just as if you had double-clicked it. It does nothing else.

![The schedule list and the Add screen](assets/screenshot.png)

## What it does

- Opens documents, programs, scripts and web links at a set time
- Schedules today, tomorrow or the day after, so always at least 48 hours ahead
- Keeps up to 10 files waiting at once
- Opens each file one time
- Keeps working while minimized
- Remembers your schedule when you close and reopen it
- Runs on Windows, Mac and Linux, and is written in Rust

## Download and start

Ready-made files are in the [`downloads`](downloads) folder.

### Windows

1. Download [`ClickLater.exe`](downloads/ClickLater.exe).
2. Double-click it. The app is not signed, so Windows may show a warning. Choose **More info**, then **Run anyway**.

### Linux (Intel/AMD, 64-bit)

1. Download [`ClickLater-Linux.tar.gz`](downloads/ClickLater-Linux.tar.gz) and unpack it.
2. Double-click `click-later`, or run `./click-later` in a terminal.

### Mac

There is no ready-made Mac app yet, so you build it once on your Mac:

1. Install Rust from <https://rustup.rs>.
2. Download this project (**Code > Download ZIP**) and unzip it.
3. Double-click `build-mac.command`. If macOS blocks it, allow it under **System Settings > Privacy & Security**. If it asks for Apple's command line tools, install them and run it again.
4. Drag `Click Later.app` into your Applications folder.

## How to use it

1. Press **Add**.
2. Press **Choose file…** and select what should open. You can also drop a file on the window or paste a web link.
3. Choose the day: today, tomorrow or the day after.
4. Choose the hour, the minute, and AM or PM. The line below shows exactly when it will open.
5. Give it a name if you like, then press **Save**.
6. Leave the app open. You can minimize it.

For example, add one file for 1 PM today, a second for 11 PM today and a third for 4 AM tomorrow. Each one opens at its own time.

In the list you can:

| Button | What it does |
| --- | --- |
| Switch | Turns a scheduled file on or off |
| **Open now** | Opens the file straight away, to check that it works |
| **Edit** | Changes the file, day, time or name |
| **Delete** | Removes it from the schedule. The file itself is not touched |

## Two useful settings

- **Start when I turn on the computer** starts the app, minimized, when you sign in. Put the app where you want to keep it before you turn this on.
- **Don't let the computer go to sleep** stops automatic sleep while the app is open. Use it for night times such as 4 AM.

## If Windows asks "Are you sure you want to run this software?"

Windows asks this before opening programs and scripts (such as `.bat` files) that came from the internet, and the file waits until someone presses **Run**. Click Later does not press it for you, because that check protects your computer. Instead, it shows a notice when you schedule such a file, so you can approve it ahead of time:

1. Press **Open Properties** in the notice.
2. Tick **Unblock** at the bottom of the General tab, then press **OK**.

Only do this for files you trust. Windows will not ask again for that file.

If your files come in a ZIP, unblock the ZIP the same way *before* you extract it. The files inside will then open without the question.

## Good to know

- The computer must be on and awake, and the app must be open.
- Closing a laptop's lid usually puts it to sleep, even with the setting above.
- If the computer was off or asleep at the chosen time, the file is marked **Missed** and is not opened late. A delay of up to 5 minutes is allowed.
- Your schedule stays on your computer. The app sends nothing over the internet.

## Testing so far

The Linux version was tested on Linux, and the Windows version with Wine, a tool that runs Windows programs on Linux. The Mac code compiles but has not been run on a Mac yet. Please open an issue if something does not work.

## Build it yourself

You need [Rust](https://rustup.rs) 1.89 or newer.

```
cargo build --release
cargo test
```

The app is created in `target/release`.

| File | What is in it |
| --- | --- |
| `src/main.rs` | The window and the background clock |
| `src/schedule.rs` | The scheduling rules and their tests |
| `src/launch.rs` | Opening files on each system |

## License

[MIT](LICENSE). You are free to use, change and share this app, as long as you keep the license notice.
