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

Look in your own list of MCP servers for `matdesk` as well, for example with `claude mcp get matdesk` or `codex mcp get matdesk`.

- **Not `Linux x86_64`:** say that there is no ready program for this system yet, and stop.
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

That is all.
