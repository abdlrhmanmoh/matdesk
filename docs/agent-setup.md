# Set up Matdesk for your person

For a coding agent with a terminal. Someone asked you to set up Matdesk: a program on their computer that gives you four tools for making seamless PBR materials from text. There are four steps, and the last line of this file is `That is all.` If you do not see it, you have only a part; get the whole file with

```sh
curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/docs/agent-setup.md
```

What you may change: the program's own folder, and one entry named `matdesk` in the settings of the agent that the person is using. Ask before anything else, before you replace a `matdesk` entry that is already there, and before you install a tool that is missing. Use no `sudo`. Never move, change or delete a folder of materials, also not for an update.

## 1. Look

```sh
uname -sm
ls -d ~/apps/matdesk ~/matdesk-materials 2>/dev/null
```

On Windows there is no `uname`, or it says `MINGW64`, `MSYS` or `CYGWIN`. Everything else here holds there too, with [the two commands for Windows](#windows) in place of those in steps 2 and 3.

Look in your own list of MCP servers for `matdesk` as well, for example with `claude mcp get matdesk` or `codex mcp get matdesk`.

- **Neither `Linux x86_64` nor Windows on 64-bit Intel or AMD:** say that there is no ready program for this system yet, and stop.
- **An entry is there:** this is an update. Note the folder of the program it starts and go on with step 2 for that folder. The entry stays as it is, and step 3 falls away. If it starts a program that the person built from source, in a folder like `target/release`, ask what they want instead.
- **Nothing is there:** go on.

## 2. Install or update

```sh
file=$(mktemp)
curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/scripts/install.sh -o "$file" && sh "$file"
```

Read the script first if you like, it is short. It gets the latest release, compares its checksum, starts the program once, sees that the four tools answer and puts it in `~/apps/matdesk`. For an update of a program in another folder, or if the person wants it elsewhere, write `MATDESK_DIR=/full/path/of/the/folder sh "$file"`; that is the folder which directly holds the file `matdesk`.

If it stops, nothing was installed or changed. Show the person its message. Do not work around the checksum.

## 3. Connect

Add a local (stdio) MCP server named `matdesk` for all projects of this person. The command is the full path of the program, without `~`, and its only argument is `--mcp`. The script printed the lines with the right path. They are, for

- **Claude Code:** `claude mcp add --scope user matdesk -- /home/you/apps/matdesk/matdesk --mcp`
- **Codex:** `codex mcp add matdesk -- /home/you/apps/matdesk/matdesk --mcp`
- **Another agent:** use its own way to add a server. Most keep a JSON file with `mcpServers`. Add this entry and leave all others as they are:

  ```json
  "matdesk": { "command": "/home/you/apps/matdesk/matdesk", "args": ["--mcp"] }
  ```

Materials are then kept in `~/matdesk-materials`, which the server makes when it first starts. If the person wants another folder, make it and write its full path after `--mcp`. The server reads and writes only there.

Read the entry back, for example with `claude mcp get matdesk`.

## 4. Tell the person

In a few lines:

- what was installed or updated, which version and where, and which entry you added to which settings;
- that the agent has to be restarted once before it sees the tools;
- where the materials are kept;
- something to ask for after the restart, such as "make me an old blue tiled wall with matdesk and show it on a sphere".

After the restart call `find_nodes` without arguments first. It gives the guide to the language and the materials to start from.

## Windows

Only for 64-bit Windows 10 and 11. This program is new and has run only under Wine so far, and these commands have not been tried on a real Windows computer. Say that to the person. If something here does not work, tell them what it said and that <https://github.com/abdlrhmanmoh/matdesk/issues> is the place for it.

The program is not signed. Never switch off, loosen or go around a protection of Windows or of an antivirus for it, and add no exception. If one of them stops the program, show the person the message and stop.

**Step 2** in PowerShell, as one block, so that it stops where something is wrong. It gets the latest release, compares its checksum, starts the program once and puts it in `apps\matdesk` in the person's user folder. For an update of a program in another folder change `$dir`.

```powershell
& {
  $ErrorActionPreference = 'Stop'
  $from = 'https://github.com/abdlrhmanmoh/matdesk/releases/latest/download/matdesk-windows-x86_64.zip'
  $dir = "$HOME\apps\matdesk"
  $new = "$env:TEMP\matdesk-" + [guid]::NewGuid()
  New-Item -ItemType Directory $new | Out-Null
  curl.exe -fsSL $from -o "$new\matdesk.zip"
  curl.exe -fsSL "$from.sha256" -o "$new\matdesk.sha256"
  $want = (-split (Get-Content -Raw "$new\matdesk.sha256"))[0]
  $have = @(certutil -hashfile "$new\matdesk.zip" SHA256)[1] -replace ' '
  if (-not $want -or $want -ne $have) { throw 'the checksum is another one, nothing was installed' }
  & "$env:SystemRoot\System32\tar.exe" -xf "$new\matdesk.zip" -C $new
  & "$new\matdesk\matdesk.exe" --version
  if ($LASTEXITCODE -ne 0) { throw 'the program does not start, nothing was installed' }
  New-Item -ItemType Directory -Force $dir | Out-Null
  # A program that runs cannot be replaced on Windows, but renamed.
  if (Test-Path "$dir\matdesk.exe") { Move-Item -Force "$dir\matdesk.exe" "$dir\matdesk-old.exe" }
  Copy-Item -Recurse -Force "$new\matdesk\*" $dir
  & "$dir\matdesk.exe" --version
}
```

Do not work around the checksum. If it stops after the old program was renamed, give that its name back.

**Step 3** with the full path that belongs to this person:

- **Claude Code:** `cmd /c claude mcp add --scope user matdesk -- "C:\Users\you\apps\matdesk\matdesk.exe" --mcp`
- **Codex:** `cmd /c codex mcp add matdesk -- "C:\Users\you\apps\matdesk\matdesk.exe" --mcp`
- **Another agent:** as in step 3, with every `\` written twice in JSON.

Write these in PowerShell or `cmd`. Git Bash changes `/c` into a path; leave `cmd /c` out there. Read the entry back and compare the path.

That is all.
