---
title: Review, commit and pull request
description: The right column's Diff, Files, Pull request, Details, Preview and Side chat tabs.
---

# Review, commit and pull request

The right column shows what a thread came to. ⌥⌘B shows or hides it,
⇧⌘B widens it over the thread, and ⌘D opens the review.

## Tabs

The column has **Diff** and **Details** to begin with. **+** (⌘T) opens
others; with its menu open, a letter picks one:

| Letter | Tab |
|---|---|
| T | Terminal |
| B | Preview |
| F | Files |
| D | Diff |
| P | Pull request (titled `#N` once there is one) |
| S | Side chat |
| V | Devices (see [Simulators and emulators](simulators.md)) |
| I | Details |

A file opens as a tab of its own. ⌘W closes a tab (or middle-click), and
⇧⌘T reopens the last one closed.

## Diff

Choose what to compare:

- **Turn *n***: what the last turn changed;
- **All**: everything the thread changed (**Uncommitted** before there is
  a turn);
- **Branch**: from where the branch left its base (main by default; the
  **against** chip chooses another) to the files now, uncommitted
  changes included;
- a commit, chosen from **Commits**;
- **Edit**: one tool call's change.

**Split view**, beside the choice, shows the files side by side (or one
above the other). The toolbar has a file tree, **Expand all files** /
**Collapse all files**, **Wrap long lines**, **Leave out changes only in
spacing**, **Hide test files**, **Find in the diff**, and **Read the
changes again**. In a folder of several repositories, a chip chooses the
repository.

**Settings › Diffs & pull requests** sets how every diff is drawn, with
a preview that follows what you pick: **Diff colors**, **Diff layout**
(**Unified** or **Split**), **Highlight changed words**, **Default diff
file state** (**Expanded**, **Collapsed**, or **Collapse large files**:
those of more than 400 changed lines), **Hide whitespace changes** and
**Hide test files**. The toolbar's toggles change the same settings.

Each file's header has its status, its path, **Copy path**, its lines
added and removed, and **Viewed**: a file you tick folds.

### Comments for the agent

Press **+** on a line to comment on it. Your comments show under their
lines, **Pending**, each with **Edit** and **Delete**; a folded file's
header counts its own. A strip over the files counts those **not sent
yet**, and **Send to *agent*** puts them in the composer as
`- path:line — comment`, for you to send.

### Commit and push

In **Review changes** (⇧⌘B widens the column over the thread), each file
under **Changes** has a checkbox: a file left out stays out of the next
commit. Under the diff:

- **Commit…** opens the commit form. **Write it** has the writer draft
  the message (with your instructions from **Settings › Writing**).
  **Commit** stages everything (but the files left out) and commits as
  you; with no message, the thread's title is used. **Commit & push**
  also pushes (`git push -u origin HEAD`).
- **Create PR** has the writer write the title and description, then
  commits, pushes and opens the pull request. On the default branch it
  first makes a branch of its own (`<prefix><name>`). GitHub's is opened
  with `gh pr create`, GitLab's with `glab mr create` where `glab` is
  installed; otherwise u0 opens the host's new pull request page in
  your browser.
- ***n* behind its upstream** offers **Pull** (fast-forward only).
- A repository with no remote, where `gh` is installed, offers **Publish,
  private** or **Public** (a new GitHub repository, pushed). × closes
  the offer for the project; it comes back only once the repository has
  had a remote and lost it. Closed, **Commit…** is offered in its place;
  **Create PR** is offered only to a repository with a remote.

u0 never changes your index or branch except when you commit.

## Pull request

The **Pull request** tab shows the branch's pull request (read with `gh`):
its state, how many checks passed, failed or are running, whether it is
behind or conflicts with its base, and the review decision.

- **Open** opens it on its host; **Check again** reads it again.
- **Watch** checks it every two minutes; when its checks finish or a
  review arrives, the agent is told in the thread.
- **Merge**, when no check failed or runs and nothing conflicts, merges it
  as **General › Pull requests › Merged as** says (squash, merge commit or
  rebase).
- **Have it fix the checks** and **Have it resolve the conflicts** hand
  the work to the agent.
- **Update branch** / **Update with rebase** bring a branch behind its
  base up to date (`gh pr update-branch`).

With **Source control & issues › Merging › Agents' credits in a squash** set to
**Taken out** (`uncredit`), a squash merge through `gh` takes agents'
`Co-authored-by` lines and "Generated with" footers out of the commit
message; people's credits stay.

## Files

The **Files** tab lists the thread's folder. **Find a file** filters it.
A file's menu has **Open**, **Open in your editor**, **Reveal in Finder**,
**Add to chat**, **Copy path** and **Copy as mention**. In an open file,
choose lines and **Comment on the lines chosen** to send them to the
agent; **Save** saves your edits; Markdown can show as **Source** or
**Rendered**. PDFs are drawn page by page.

## Details

The **Details** tab shows the thread: **Context** (tokens used of the
agent's window, the agent, mode, working folder, worktree, when it
began, what it used), **Checkpoints** (one a turn, with the files it
changed), **Linked** (pull requests and issues linked to it), **Plan**,
**Background tasks**, **Servers**, **Terminals** and **Lineage**.
**Choose what shows here** hides sections (`hidden_details`).

## Preview

The **Preview** tab shows a web page beside the thread. With none open
(**No preview yet**), it lists the **Local servers** the thread's
terminals printed and the addresses **Recently used**: choose one to open
it. You
can also type an address in its bar and press Return: a URL
(`localhost:5173` is read as `http://localhost:5173`), or the path of an
HTML file of yours (only typed, or opened lately: a file a repository's
`u0.json` names is not shown). The drawer's **Open preview** opens its script's
address here too.

On macOS the page shows in the system's own web view (WKWebView); u0
bundles no browser engine, and its menus and dialogs draw above the page.
The bar has **Back**, **Forward**, **Reload** (**Stop** while it loads),
the address and **More actions**: **Reload**, **Reload, skipping the
cache**, **Copy address**, **Open in your browser**, **Add a screenshot to
the chat** (the page alone, as the web view draws it, never a window or
notification over it, beside what you write), **Viewport** (**Responsive**,
**iPhone 16**, **iPad**, **Desktop 1440**: a width wider than the column is
zoomed to fit), **Zoom** (**Zoom in**, **Zoom out** and **Actual size**;
the bar says the zoom) and **Close the page**; **Viewport** and **Zoom**
say what is set beside them. **Open in your browser**
names the browser it opens. Under it, a strip names the dev server the page is of
(its menu, **Dev servers your terminals printed**, switches to another,
each with its command, address and machine, and has **Open an address…**,
which puts you in the bar to type one), the machine it runs on, and **Open in
your browser**; a page of a port brought from another Mac says so under
the strip, with **Stop**. A window a page asks for, or a
download it starts, goes to your browser if it is a web address (one in
five seconds), and nowhere else: nothing is saved by u0. Only a web
address is ever handed to your browser; a file page has no **Open in your
browser**. A page goes on only to web
addresses; one opened as a file stays on that file. When nothing answers
at a page's address on this Mac (most often, its dev server is not
running; for a port brought from another Mac, that Mac may be out of
reach too), u0 says so in its place: **Can't reach** the address, with
**Try again** (the strip keeps **Open in your browser**); **Reload** looks again too,
and the strip's dot turns red. A page elsewhere is reached as the system
reaches it, through its proxy or VPN, and the web view says if it
cannot.

A page opens only when you open it, never from what an agent says. It is
hidden while another tab or thread is shown, and closed with its tab. On
Windows and Linux, u0 shows no page yet: a dev server opens in your
browser.

**Settings › Browser** has **Open pages in** (**u0's Preview** or **Your
browser**: where the drawer's Open preview and a ⌘-clicked address go),
**Web engine**, **⌘-click a printed address** (⌥⌘-click opens your
browser), **Your browser** (which browser **Open in your browser** uses:
the system default, or one of those on this Mac, **Use this browser**)
and **Website data**: **Clear…** forgets the cookies, storage and cache
the pages you opened kept, apart from your browser's. That store is
u0.app's: every home (`U0_HOME`) on this Mac shares it.

## Side chat

The **Side chat** tab asks the agent a question beside the thread: it
knows the whole thread, and nothing said there goes back into it. **Add
to chat** quotes its last answer into the thread. Its line names who
answers (**Ask Sonnet on the side…**), and holds while the agent
answers.

## Terminals

⌘J opens the drawer of terminals for the thread's folder: **New
terminal**, up to four **Side by side** or **One above another**. A
terminal's menu has Copy, Paste, Select all, Jump to latest, Clear, and
**Ask *agent* about it**; chosen text can be asked about too. An address
such as `http://localhost:3000` printed in a terminal can be opened.

## A repository's own commands {#repository-commands}

A `u0.json` at a repository's root names commands, run from the
drawer's **Scripts**:

```json
{
  "scripts": [
    { "name": "dev", "command": "npm run dev", "preview": "http://localhost:3000" },
    { "name": "setup", "command": "npm ci", "worktree": true, "wait": true }
  ],
  "sparse": ".sparse-checkout"
}
```

| Key | Meaning |
|---|---|
| `name`, `command` | Required. |
| `worktree` | Run it in each new worktree as it is made. |
| `wait` | With `worktree`: the first message waits until it has run. |
| `settle` | Run it in the thread's worktree each time the thread settles. |
| `stop` | Stop it, and close its terminal, when the thread settles. |
| `preview` | The address **Open preview** opens in the Preview tab. |
| `sparse` | A file of sparse-checkout patterns (non-cone) for new worktrees. |

Unknown keys are an error. **Add a script to u0.json** in the drawer
writes the file for you. A script can be bound to a key as
`"action": "script:<name>"` (see [Keybindings](reference/keybindings.md#keybindingsjson)).
