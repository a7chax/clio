---
name: merge-and-delete-branch
description: Use when merging a pull request (GitHub) or merge request (GitLab), or when the user asks to merge a branch, "merge it", or "create a PR and merge it". Deletes the merged branch on the remote and locally as part of the merge.
---

# Merge and delete the branch

The user wants the source branch gone once its pull request is merged. Do it as part of the merge, without asking again. This skill does not authorize a merge: merge only when the user asked for it.

## Before merging

Keep the branch, and say why, if any of these is true:

- It is the default branch, protected, or long-lived, such as `main`, `master`, `develop`, `staging` or `release/*`.
- It belongs to a fork or to someone else, and the user did not ask to delete it.
- Another open pull request uses it as its base or its source. Deleting it can close that one.
  - GitHub: `gh pr list --state open --base <branch>` and `gh pr list --state open --head <branch>`
  - GitLab: `glab mr list --target-branch <branch>` and `glab mr list --source-branch <branch>`
- The user asked to keep it.

## Merge

1. Note the head commit: `SHA=$(git rev-parse <branch>)`. It must equal the pull request's head commit. If local commits are not pushed, stop and tell the user.
2. Merge in the way the repository uses (merge, squash or rebase):
   - GitHub: `gh pr merge <number> --merge --match-head-commit $SHA`
   - GitLab: `glab mr merge <number> --sha $SHA --remove-source-branch`
3. Check that the state is really `MERGED` (GitLab: `merged`). With auto-merge or a merge queue it may still be waiting. Delete nothing until it is merged.

## Delete the branch

1. Remote, if it still exists. The lease refuses the deletion if someone pushed after the merge:
   `git push --force-with-lease=<branch>:$SHA origin :<branch>`
2. Local:
   - `git switch <base> && git pull --ff-only`
   - `git branch -d <branch>`
   - After a squash or rebase merge, `-d` refuses because the commits differ. Use `git branch -D <branch>` only if the pull request is merged and the branch still points to `$SHA`.
   - If a worktree has the branch checked out, leave the local branch and tell the user. Do not remove a worktree that has uncommitted changes.
3. Run `git fetch --prune` and confirm with `git ls-remote --heads origin <branch>`, which should print nothing.

If the deletion is refused, for example for lack of permission, do not work around it. Report it.

## Report

Say that the pull request is merged and the branch is deleted on the remote and locally, or which part was kept and why. The commits stay in the base branch, and GitHub and GitLab can restore the branch from the pull request page.
