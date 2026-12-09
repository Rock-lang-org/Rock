# Installation

The first step is to install the Rock toolchain. We will install Rock through `rockup`, a command-line tool for managing Rock versions and associated tools (`rock`, the compiler `rockc`, and the language server `rock-lsp`).

You will need an internet connection for the download, and a platform C linker so Rock can link compiled executables. LLVM is bundled directly into the toolchain, so you do **not** need to install LLVM separately.

## Prerequisites

| Platform | What you need |
| --- | --- |
| **Linux (x86-64, glibc 2.39+)** | `build-essential`, `curl`, `ca-certificates` |
| **macOS (Apple silicon or Intel)** | Xcode Command Line Tools (`xcode-select --install`) |
| **Windows 10 1803+ (x64)** | Visual Studio Build Tools with *"Desktop development with C++"* |

## Installing `rockup` on Linux or macOS

Open a terminal and run:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://github.com/Rock-lang-org/Rock/releases/download/v0.8.2/install.sh | sh -s -- v0.8.2
```

The script downloads `rockup`, installs the `v0.8.2` toolchain, and adds `~/.rockup/bin` to your shell `PATH`. Restart your terminal (or source your shell profile) if `rock` is not immediately found.

## Installing `rockup` on Windows

Open a **Developer PowerShell** (or *x64 Native Tools Command Prompt* so the MSVC linker is available) and run:

```powershell
& ([scriptblock]::Create((irm https://github.com/Rock-lang-org/Rock/releases/download/v0.8.2/install.ps1))) v0.8.2
```

`rockup` installs the toolchain and configures your user `PATH` automatically.

## Checking Your Installation

To verify that Rock is installed correctly, open a terminal and run:

```sh
rock --version
```

You should see the installed version number printed back to you.

## Updating

Once `rockup` is installed, updating to a newer release is two commands:

```sh
rockup self update
rockup install v0.8.2
rockup default v0.8.2
```

> **Note:** If you want to build Rock from source, pin toolchains per project, or connect an editor via `rock-lsp`, see [Appendix C](appendix-03-tooling.md) (Tooling and Editor Setup).

Now that Rock is installed, let's write your first program!
