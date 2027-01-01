# ADR 0039: Commits are read from this disk, and only shown

- Status: accepted
- Date: 2027-01-01

## Context

Half of what a developer did in a day is in git, and kasl knew of it only through the GitLab plugin: commits that were pushed, to that one host, over the network, with a token. Work on a branch of one's own, or in a repository hosted elsewhere or nowhere, had to be typed in again.

GitLab left the core ([ADR 0010](0010-gitlab-leaves-the-core.md)) because an integration with somebody's server is a plugin's business. A repository on this disk is no such thing: there is no server, no account and no token.

## Decision

**kasl reads the repositories named in `git.repositories` with the git that is installed.** A library would read them without a process, and would have to agree with git about includes, worktrees, `.mailmap` and ownership checks, which decide whose a commit is and whether it may be read at all. Starting git costs a tenth of a second where it is slow, and a folder of repositories is read side by side.

**Nothing goes out.** `git log` is run with lazy fetching off and asks no terminal. The commits are in `kasl standup`, in the text of `kasl report` and among the candidates of `kasl task find`. They are not in the day's JSON document: that document is what plugins and the SiServer report are made from, and a subject line of one customer's repository is not to travel in another one's report. A commit somebody picks in `task find` becomes a task, and a task goes where tasks go.

**Whose a commit is, is the author's address**: the repository's own `user.email`, or the ones in `git.authors`. **When it was made is the author's date**, so rebasing yesterday's branch this morning does not fill today.

**One piece of work is told once**: a commit picked onto another branch, a second worktree or clone of the same repository, and a commit that is a task of the day already.

**A repository that cannot be read is a warning** beside the output. The day is told without it, and after ten seconds the reading is over whatever has not answered.

## Consequences

- Nothing is read until a repository is named; kasl does not go looking for them.
- A week lists how many commits went where. Their subjects would be a log, and git has one.
- The assistant's tools do not hand commits over; an assistant in a repository reads git itself.
