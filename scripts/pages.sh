#!/bin/sh
# Put the web pages of web/ on a local branch named "pages", ready for GitHub Pages:
# sh scripts/pages.sh [FOLDER of a finished scripts/web.sh]. Pushes nothing. See web/README.md.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
[ -z "$(git status --porcelain)" ] || { echo "commit or put away the changes first"; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
if [ $# -gt 0 ]; then site=$1; else site=$work/site; sh scripts/web.sh "$site"; fi
mkdir "$work/pages"
cp -R "$site/live" "$site/try" "$work/pages/"
rm "$work/pages/live/_headers" "$work/pages/try/_headers"
cp LICENSE THIRD_PARTY.md "$work/pages/"
mkdir "$work/pages/docs"
cp docs/png-notices.md docs/libm-notices.md "$work/pages/docs/"
# Serve the files as they are, without a site generator.
: > "$work/pages/.nojekyll"
cat > "$work/pages/index.html" <<'HTML'
<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<title>Try matdesk</title>
<meta http-equiv="refresh" content="0; url=try/">
<p><a href="try/">Try matdesk</a> · <a href="live/">A live zellige</a></p>
</html>
HTML
export GIT_INDEX_FILE="$work/index"
git --work-tree="$work/pages" add -A -f .
tree=$(git write-tree)
parent=$(git rev-parse -q --verify refs/heads/pages || git rev-parse -q --verify refs/remotes/origin/pages || true)
commit=$(git commit-tree "$tree" ${parent:+-p "$parent"} -m "Web pages of $(git rev-parse --short HEAD)")
git update-ref refs/heads/pages "$commit"
echo "branch pages is at $commit"
