<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
SPDX-License-Identifier: Apache-2.0
-->

# Server staging recovery

Server roots use `.jubarte-staging/<owner>/lock`. A server and any pending
publication retain the exclusive owner lock. Startup scans only this container,
never the document tree. It recovers marked staging only after acquiring a dead
owner's lock. A single 4096-entry budget spans all owners and traversal stops at
32 levels. Symlink directories and marker/lock symlinks are never followed.
Cleanup errors produce at most one diagnostic per startup and do not block reads.
A root whose private staging cannot be initialized refuses publication.

Publication uses an atomic no-clobber hard link from the container. A mount
inside the root may be on a different filesystem; `CrossesDevices` is a typed
refusal, with no output committed. There is no per-directory staging fallback.
Legacy staging outside the container is preserved: neither its name nor its
marker proves that another server has stopped using it.

## Remaining creation/open gap (arthrod/jubarte#232, N6)

The parent-chain builder still has a gap between successful `create_dir` and
obtaining the first handle with `open_dir`. An open failure can leave an empty
created directory. The same kernel limitation applies to creating a private
staging directory. Once a handle has been obtained, rollback removes by identity.

This item is deliberately left unresolved. Recording a parent/name before the
open does not record the created directory's identity. Removing that name on an
open error could delete an unrelated empty directory substituted by another
writer, reintroducing the cleanup defect the previous fixes closed. A separate
metadata check followed by pathname deletion has the same race. Neither the
cap-std API nor portable POSIX `mkdirat` atomically returns the created handle.

A complete fix needs an explicit atomic create-and-open facility per platform,
or a redesign that constructs missing directory chains under already-held
private handles and installs them with a no-replace primitive. That should have
fault-injection and name-substitution regressions on both Unix and Windows.
Leaving a possible empty directory is preferable to claiming safe rollback while
silently deleting a replacement. No closure is claimed for #232.
