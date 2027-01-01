# Connect Matdesk to an agent

This is one program for 64-bit Intel or AMD Linux. It needs no installation, no Rust, no GPU and no network. The materials in `examples/` are there to look at and to try; the program does not need them.

An agent that can use a terminal does all of this by itself: paste the line under [Connect an agent](https://github.com/abdlrhmanmoh/matdesk#connect-an-agent) in the README. With the zip already here, tell it "set up Matdesk from this folder, the steps are in CONNECT.md".

## By hand

1. Unpack the zip somewhere permanent:

   ```sh
   mkdir -p ~/apps
   unzip matdesk-linux-x86_64.zip -d ~/apps
   ~/apps/matdesk/matdesk --version
   ```

   If that says "Permission denied", run `chmod +x ~/apps/matdesk/matdesk` first.

2. Add it to the agent, in the way of yours:

   ```sh
   claude mcp add --scope user matdesk -- ~/apps/matdesk/matdesk --mcp    # Claude Code
   codex mcp add matdesk -- ~/apps/matdesk/matdesk --mcp                  # Codex
   ```

   Most others read a JSON file with this in it. Write your full path, not `~`:

   ```json
   {
     "mcpServers": {
       "matdesk": {
         "command": "/home/you/apps/matdesk/matdesk",
         "args": ["--mcp"]
       }
     }
   }
   ```

3. Restart the agent. It should list four tools: `find_nodes`, `write_graph`, `look` and `export_maps`. The first call is `find_nodes` with no arguments. It returns the guide, materials to start from and every node.

Materials are kept in `~/matdesk-materials`, and finished maps in `exports` there. For another folder, make it and write its full path after `--mcp`. Matdesk only reads and writes inside that folder. Any `.ttf` font copied into it can be used by `text`, Arabic included.

## Update

```sh
curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/scripts/install.sh | sh
```

[The script](https://github.com/abdlrhmanmoh/matdesk/blob/main/scripts/install.sh) puts the latest release over the one in `~/apps/matdesk`; for another folder end the line with `| MATDESK_DIR=/full/path sh`. Unpacking the new zip over the old folder with `unzip -o` does the same. Then restart the agent. Its settings and your materials stay as they are. `matdesk --version` shows which version is in place.

To remove Matdesk, take the entry out of the agent's settings and delete the program's folder. The materials are in a folder of their own.
