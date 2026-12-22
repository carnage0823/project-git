# What the app covers

Every command of Git, and whether the app offers it. Made from `src/coverage.json`.

## In the app (40)

- `add`: Choose which changes to commit (Now)
- `annotate`: Another name for blame (Files)
- `bisect`: Find the commit that broke something (More)
- `blame`: See who last changed each line (Files)
- `branch`: Create, rename or delete a branch (Side list)
- `check-ignore`: Ask why a file is hidden (Hidden)
- `checkout`: Open another branch, or bring back a file (Side list, History)
- `cherry-pick`: Copy a commit to another branch (History)
- `clean`: Delete new files, with Discard. Files hidden from Git are left alone (Now)
- `clone`: Download a project (Start page)
- `commit`: Save changes to the history, add to the last commit, or change its message (Now, More)
- `config`: Choose the account, name and email for one project (Now)
- `diff`: See changed lines (Now, History, Compare)
- `fetch`: Check for updates (Now)
- `init`: Start using Git in a folder (Start page)
- `init-db`: An older name for init (Start page)
- `log`: See the history, of everything or of one file (History, Files)
- `merge`: Combine two branches (Branch page)
- `merge-tree`: Check beforehand whether branches clash (Compare, Branch page)
- `mergetool`: Decide what to keep when two sides clash (Now)
- `mv`: Rename or move a file in your file manager, then commit (Now)
- `pull`: Get updates (Now, Branch page)
- `push`: Upload, or replace the online copy (Now, Branch page, More)
- `rebase`: Move a branch onto another (More)
- `reflog`: Recover lost work (More)
- `remote`: Put a project on GitHub, connect to an online copy, or disconnect (Now, More)
- `reset`: Undo a commit, or go back to an earlier one (Now, History)
- `restore`: Discard changes, or bring back an old version of a file (Now, History)
- `revert`: Reverse a commit (History)
- `rm`: Stop tracking a file. Delete it in your file manager, then commit (Now, Hidden)
- `show`: See what one commit changed (History)
- `stage`: Another name for add (Now)
- `stash`: Set work aside and bring it back (Now)
- `status`: See what changed (Now)
- `submodule`: Download the projects inside this one (More)
- `switch`: Open another branch, or an old version (Side list, History)
- `tag`: Mark a version (More, History)
- `version`: See which Git is installed (Start page)
- `whatchanged`: An older form of log (History)
- `worktree`: Open branches side by side in their own folders (More)

## Not yet (33)

- `am`: Apply commits received by email
- `apply`: Apply a patch file
- `archive`: Save a version as a zip file
- `bugreport`: Collect facts for a bug report about Git
- `bundle`: Pack a project into one file, to pass on without the internet
- `cherry`: Find commits that are not on the other branch yet
- `count-objects`: See how much space a project takes
- `describe`: Name a version by the nearest mark
- `diagnose`: Collect technical facts about a project
- `difftool`: See changes in another program
- `fast-export`: Export a history for another system
- `fast-import`: Import a history from another system
- `filter-branch`: Rewrite the whole history. Risky, and Git itself advises against this command
- `format-patch`: Save commits as files to send by email
- `fsck`: Check a project for damage
- `gc`: Clean up to save space. Git also does this by itself
- `grep`: Search inside all files
- `hook`: Run a project's own checks by hand
- `ls-remote`: List what is online without downloading
- `maintenance`: Clean up at regular times
- `notes`: Attach notes to commits
- `p4`: Exchange work with Perforce
- `quiltimport`: Import a series of patches made with Quilt
- `range-diff`: Compare two versions of the same series of commits
- `replace`: Show another object in place of one
- `request-pull`: Write a summary to ask for a merge
- `rerere`: Remember how clashes were decided
- `send-email`: Send commits by email
- `shortlog`: See who made which commits
- `sparse-checkout`: Keep only some folders of a large project
- `subtree`: Keep another project inside a folder
- `verify-commit`: Check who signed a commit
- `verify-tag`: Check who signed a version mark

## Behind the scenes (87)

Used by Git itself, by servers or by this app. There is nothing to offer by hand.

`cat-file`, `check-attr`, `check-mailmap`, `check-ref-format`, `checkout-index`, `citool`, `column`, `commit-graph`, `commit-tree`, `credential`, `credential-cache`, `credential-osxkeychain`, `credential-store`, `daemon`, `diff-files`, `diff-index`, `diff-tree`, `fetch-pack`, `fmt-merge-msg`, `for-each-ref`, `for-each-repo`, `fsck-objects`, `get-tar-commit-id`, `gitk`, `gui`, `hash-object`, `help`, `http-backend`, `http-fetch`, `http-push`, `imap-send`, `index-pack`, `interpret-trailers`, `ls-files`, `ls-tree`, `mailinfo`, `mailsplit`, `merge-base`, `merge-file`, `merge-index`, `merge-octopus`, `merge-one-file`, `merge-ours`, `merge-recursive`, `merge-recursive-ours`, `merge-recursive-theirs`, `merge-resolve`, `merge-subtree`, `mktag`, `mktree`, `multi-pack-index`, `name-rev`, `pack-objects`, `pack-redundant`, `pack-refs`, `patch-id`, `pickaxe`, `prune`, `prune-packed`, `read-tree`, `receive-pack`, `remote-ext`, `remote-fd`, `remote-ftp`, `remote-ftps`, `remote-http`, `remote-https`, `repack`, `rev-list`, `rev-parse`, `send-pack`, `shell`, `show-branch`, `show-index`, `show-ref`, `stripspace`, `symbolic-ref`, `unpack-file`, `unpack-objects`, `update-index`, `update-ref`, `update-server-info`, `upload-archive`, `upload-pack`, `var`, `verify-pack`, `write-tree`
