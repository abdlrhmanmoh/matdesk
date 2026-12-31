# Connect Matdesk to an agent on Windows

This is one program for 64-bit Windows 10 and 11 on Intel or AMD. It needs no installation, no Rust, no GPU and no network. It is not signed, so Windows may warn about it the first time; the warning means that Windows does not know the program, not that it found something. The materials in `examples` are there to look at and to try; the program does not need them.

It is a program for agents and has no window. Opening it with a double click only flashes a black one.

1. Unpack the zip somewhere permanent, for example so that `C:\Users\you\apps\matdesk\matdesk.exe` exists, and make a folder for the agent's materials, such as `C:\Users\you\matdesk-materials`. In PowerShell:

   ```powershell
   mkdir "$HOME\apps", "$HOME\matdesk-materials"
   Expand-Archive matdesk-windows-x86_64.zip "$HOME\apps"
   & "$HOME\apps\matdesk\matdesk.exe" --version
   ```

2. Add it to the agent as a local (stdio) MCP server named `matdesk`. Use full paths. In JSON every `\` is written twice:

   ```json
   {
     "mcpServers": {
       "matdesk": {
         "command": "C:\\Users\\you\\apps\\matdesk\\matdesk.exe",
         "args": ["--mcp", "C:\\Users\\you\\matdesk-materials"]
       }
     }
   }
   ```

   An agent that adds servers from a terminal takes the same command after its own `mcp add matdesk --`. Do not end the folder with `\`.

3. Restart the agent. It should list four tools: `find_nodes`, `write_graph`, `look` and `export_maps`.

4. The first call is `find_nodes` with no arguments. It returns the guide, materials to start from and every node.

Matdesk only reads and writes inside the materials folder. Finished maps go to `exports` there. Any `.ttf` font copied into it can be used by `text`, Arabic included. Names in graphs and tools take `/` between folders, also on Windows.

## Update

Close the agent first, because Windows does not replace a program that runs. Unpack the new zip over the old folder and start the agent again. The materials are in another folder and stay as they are. `matdesk.exe --version` shows which version is in place.
