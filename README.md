<p align="center">
  <img src="docs/images/icon.png" width="88" alt="">
</p>

<h1 align="center">Starleap</h1>

<p align="center">
  A desktop app that runs several AI sessions side by side, on your own logins.<br>
  You talk to one main session, it hands out the work, and what changes things waits for your yes.
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/home-light.webp">
    <img src="docs/images/home-dark.webp" width="900" alt="Starleap's home page, asking What do you want to make? with buttons for sound, 3D, pictures, pages and apps, and code">
  </picture>
</p>

It works with Claude Code, Codex, Gemini CLI and local models through llama.cpp. It's written in Rust and TypeScript with [Tauri](https://tauri.app), and made for Windows first.

> **Status:** Work in progress. This is a personal project that you build from source. There's no installer to download yet, and things change often. Windows is where it's used and tested. The Mac app builds and starts in GitHub's checks, but has hardly been tried on a real Mac.

## What it does

### Several sessions, one place to talk

- The **main session** takes what you want in your own words, starts other sessions in the right folders with a brief, and tells you when one is done or needs you.
- Every session is a real session of the tool you already use, so with Claude Code your skills, commands, hooks and `CLAUDE.md` keep working.
- When a Claude chat gets long, it carries on in a fresh session with short notes, so each step sends less.
- Each session has a **trust level**, from asking every time to acting freely. Deleting and force-pushing still wait for you at every level.

### Methods: a way of working, written down

A method is a set of stages: who does each one, what runs at the same time, and what has to be true before it goes on. A check is done by a new session that didn't do the work. There are 18 to start with, for building, design, 3D, audio, research and more, and you can make your own.

<p align="center">
  <img src="docs/images/method.webp" width="760" alt="A method running: a contract is done, an interface and a server are being made at the same time, and a join and a check come after">
</p>

### The Studio: see it while it's made

Pages, code changes, pictures, sound and 3D open next to the chat, and you can change them by hand or by asking.

- **Beats** you can hear, see and change note by note, with export to WAV and MIDI.
- **3D** characters, figures and objects, with export to GLB.
- **Pictures, songs and photo to 3D** through your own [ComfyUI](https://github.com/comfyanonymous/ComfyUI).
- **Design** reads the colors, type and spacing of a project and draws them as one sheet.

<table>
  <tr>
    <td width="61%"><img src="docs/images/character.webp" alt="An anime character running in the 3D page, with sliders for height, build and more"></td>
    <td width="39%"><img src="docs/images/beat.webp" alt="A beat with drums, bass, pad and melody on a grid"></td>
  </tr>
</table>

### Talk to it

Hold a key and speak, and have replies read aloud. Whisper and Kokoro run on your own computer, after a one-time download that you start.

On Windows there's also a small **companion** that floats over your other apps and listens for its wake words.

<p align="center">
  <img src="docs/images/orb.webp" width="600" alt="The companion in five states: waiting, listening, thinking, speaking and needing your yes">
</p>

### Let it use your screen (Windows)

It can read the window you're in, and press, scroll and type there. Both are off until you turn them on. Clicks and typing ask first, and pressing Esc twice stops it.

### Your phone

Chat with the main session and answer what waits for your yes from your phone's browser, over your own [Tailscale](https://tailscale.com) network. It's off until you turn it on, and clicking and typing on the computer can't be allowed from there.

<p align="center">
  <img src="docs/images/phone.webp" width="520" alt="The phone page: a chat about a test run, and a card asking to allow a command">
</p>

## Who it's for

People who already use an AI coding tool, want more than one session going at a time, and like to see and approve what happens. You need to be comfortable building an app from source.

## Your data

- **Your own logins.** Starleap starts the command-line tools you're signed in to. It never sees your password or key, and it has no account or server of its own.
- **Your chats** are saved in a folder on your computer. What you send in a session still goes to the AI you picked, under your account with them. A local model keeps it on your computer.
- **Your voice** is turned into text on your computer, and the recording isn't saved.
- **Private windows** (Windows): bank and payment sites, password managers, authenticator apps and private browsing are kept from the AI when it reads your screen, and you can add your own. It doesn't cover everything: not a picture you paste yourself, a session that takes its own screenshot through the terminal, the title of a bank's tab in the background, a card form inside an ordinary page, or a bank it doesn't know until you add it.

The guide has the details under [Private windows](docs/GUIDE.md#private-windows) and [Security](docs/GUIDE.md#security).

## Build and run it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20 or later, and at least one of the agents below.

### Windows

Also needed: Rust's MSVC toolchain with the Visual Studio C++ build tools, WebView2 (already part of Windows 11), and LLVM for building the voice engine: `winget install LLVM.LLVM`.

```powershell
git clone https://github.com/Marcelx8/starleap.git
cd starleap\apps\desktop
npm install
npm run tauri dev      # run from source
npm run tauri build    # installer in ..\..\target\release\bundle
```

With an NVIDIA card you can build in a faster and more accurate speech model: see [Whisper turbo on the graphics card](docs/GUIDE.md#whisper-turbo-on-the-graphics-card).

### Mac (Apple silicon)

Also needed: the Xcode command-line tools, `xcode-select --install`.

```sh
git clone https://github.com/Marcelx8/starleap.git
cd starleap/apps/desktop
npm install
npm run tauri dev                          # run from source
npm run tauri build -- --bundles app,dmg   # app in ../../target/release/bundle/macos
```

Reading and acting on the screen and the companion are for Windows only. The app isn't signed, so read [On a Mac](docs/GUIDE.md#on-a-mac) before you open it on another Mac.

### Agents

Install the ones you use, then sign in from **Agents** in the app or in your terminal.

| Agent | Install | Sign in |
|---|---|---|
| Claude Code | `npm install -g @anthropic-ai/claude-code` | `claude auth login` |
| Codex | `npm install -g @openai/codex` | `codex login` |
| Gemini CLI | `npm install -g @google/gemini-cli` | `gemini`, then choose Sign in with Google |
| Local model | [llama.cpp](https://github.com/ggml-org/llama.cpp) | none: `llama-server -m your-model.gguf --jinja --port 8080` |

Claude Code is supported best. The main session, methods and approvals in the app are made for it. Codex and Gemini run in a terminal inside the app and ask there. Local models can write and explain, but can't read or change files.

## Finding your way around

- [docs/GUIDE.md](docs/GUIDE.md) is the full guide. The app shows the same text, and fills in its name where the file says `{app}`.
- [docs/PLAN.md](docs/PLAN.md) holds the design and the build notes.
- `apps/desktop` is the app, and `crates` holds the Rust libraries and a small command-line tool:

```sh
cargo run -p agent-cli -- doctor        # which agents are installed and signed in
cargo run -p agent-cli -- cc "say hi"   # one Claude Code task in the terminal
```

**Why does it say agent-rs in places?** That was the project's first name. The folders, crates, the built app's file name and the data folder keep it, so that settings and saved sessions stay where they are.

To run the tests:

```sh
cargo test -p agent-core -p agent-cc -p agent-store -p agent-cli   # everything but the desktop app
cd apps/desktop && npm test                                        # after npm install
```

## Thanks

The way the 3D character builder works, a drawing first and then a body, hair from strands and checks from every side, comes from [anime-pilot](https://github.com/andrewtdiz/anime-pilot) by Andrew DiZenzo.

## License

[MIT](LICENSE)
