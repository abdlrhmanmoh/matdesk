#!/bin/sh
# Install or update the ready Matdesk program for 64-bit Intel or AMD Linux:
#
#   curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/scripts/install.sh | sh
#
# It writes into one folder, ~/apps/matdesk, and changes no settings of the shell or of an agent.
# MATDESK_DIR=/another/folder puts it somewhere else. MATDESK_FROM is the address that holds the
# zip and its .sha256, a file:///folder too. To remove Matdesk, delete its folder.
set -eu

# In a function, so that half a download runs nothing.
main() {
    zip=matdesk-linux-x86_64.zip
    from=${MATDESK_FROM:-https://github.com/abdlrhmanmoh/matdesk/releases/latest/download}
    dir=${MATDESK_DIR:-${HOME:?"no home folder; set MATDESK_DIR"}/apps/matdesk}
    dir=${dir%/}
    case $dir in
        /?*) ;;
        *) stop "MATDESK_DIR has to be a full path that starts with /" ;;
    esac
    case "$(uname -s) $(uname -m)" in
        "Linux x86_64" | "Linux amd64") ;;
        *) stop "the ready program is for 64-bit Intel or AMD Linux, and this is $(uname -s) $(uname -m)" ;;
    esac
    # Something else with this name stays as it is.
    old=
    if [ -e "$dir" ] && [ -n "$(ls -A "$dir" 2>/dev/null || echo file)" ]; then
        old=$("$dir/matdesk" --version 2>/dev/null </dev/null) || old=
        case $old in
            "matdesk "*) ;;
            *) stop "$dir is there and holds something else; choose another folder with MATDESK_DIR" ;;
        esac
    fi

    work=$(mktemp -d)
    trap 'rm -rf "${work:?}"' EXIT
    say "getting $from/$zip"
    get "$from/$zip" "$work/$zip" && get "$from/$zip.sha256" "$work/sum" ||
        stop "could not download it"
    want=$(cut -d ' ' -f 1 "$work/sum")
    have=$(sha256sum "$work/$zip" | cut -d ' ' -f 1)
    [ -n "$want" ] && [ "$want" = "$have" ] ||
        stop "the download is not the file that was published; nothing was installed"
    unpack "$work/$zip" "$work/new"
    chmod 755 "$work/new/matdesk/matdesk"
    new=$("$work/new/matdesk/matdesk" --version </dev/null) || stop "the program does not run here"
    answers "$work/new/matdesk/matdesk" || stop "the program does not answer as a server"

    mkdir -p "$dir"
    # The program goes in last and in one move, also while an agent still runs the old one.
    mv "$work/new/matdesk/matdesk" "$work/program"
    cp -R "$work/new/matdesk/." "$dir/"
    cp "$work/program" "$dir/matdesk.new"
    mv -f "$dir/matdesk.new" "$dir/matdesk"

    if [ -n "$old" ]; then say "updated $old to $new in $dir"; else say "installed $new in $dir"; fi
    say "its four tools answer"
    cat <<TEXT

Connect it, with the line of your agent:

  Claude Code   claude mcp add --scope user matdesk -- "$dir/matdesk" --mcp
  Codex         codex mcp add matdesk -- "$dir/matdesk" --mcp
  others        {"mcpServers": {"matdesk": {"command": "$dir/matdesk", "args": ["--mcp"]}}}

Then restart the agent. Materials go to ~/matdesk-materials, or to a folder named after --mcp.
An agent that is connected already needs only the restart.
TEXT
}

say() { echo "matdesk: $*"; }
stop() {
    echo "matdesk: $*" >&2
    exit 1
}
get() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$2" "$1"
    else
        stop "needs curl or wget"
    fi
}
unpack() {
    if command -v unzip >/dev/null 2>&1; then
        unzip -q "$1" -d "$2"
    elif command -v python3 >/dev/null 2>&1; then
        python3 -I -m zipfile -e "$1" "$2"
    else
        stop "needs unzip or python3"
    fi
}
# The server lists its tools, in an empty folder of its own.
answers() {
    mkdir "$work/materials"
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"install","version":"1"}}}' \
        '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
        '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' |
        "$1" --mcp "$work/materials" > "$work/answer" || return 1
    for tool in find_nodes write_graph look export_maps; do
        grep -q "\"$tool\"" "$work/answer" || return 1
    done
}

main
