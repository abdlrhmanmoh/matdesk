# Connect Matdesk to an agent

This is one program for 64-bit Intel or AMD Linux. It needs no installation, no Rust, no GPU and no network. The materials in `examples/` are there to look at and to try; the program does not need them.

1. Unpack the zip somewhere permanent and make a folder for the agent's materials:

   ```sh
   mkdir -p ~/apps ~/matdesk-materials
   unzip matdesk-linux-x86_64.zip -d ~/apps
   ~/apps/matdesk/matdesk --version
   ```

   If that says "Permission denied", run `chmod +x ~/apps/matdesk/matdesk` first.

2. Add it to the agent as a local (stdio) MCP server named `matdesk`. Use full paths, not `~`:

   ```json
   {
     "mcpServers": {
       "matdesk": {
         "command": "/home/you/apps/matdesk/matdesk",
         "args": ["--mcp", "/home/you/matdesk-materials"]
       }
     }
   }
   ```

   An agent that adds servers from a terminal takes the same command after its own `mcp add matdesk --`.

3. Restart the agent. It should list four tools: `find_nodes`, `write_graph`, `look` and `export_maps`.

4. The first call is `find_nodes` with no arguments. It returns the guide, materials to start from and every node.

Matdesk only reads and writes inside the materials folder. Finished maps go to `exports` there. Any `.ttf` font copied into it can be used by `text`, Arabic included.

## Update

Download the zip of the [latest release](https://github.com/abdlrhmanmoh/matdesk/releases/latest), unpack it over the old folder with `unzip -o matdesk-linux-x86_64.zip -d ~/apps`, and restart the agent. The materials are in another folder and stay as they are. `matdesk --version` shows which version is in place.
