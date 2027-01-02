Memory stays flat while a recording runs. Same features, same video quality.

**This is a changed version of Rewarp**, a fork by cpaltick based on [reqonn/Rewarp](https://github.com/reqonn/Rewarp). All credit for Rewarp goes to reqonn and contributors.

### Fixed
- RAM no longer rises over the length of a recording (manual recording and instant replay). To make a clip ready the moment recording stops, Rewarp keeps a list of every picture and every sound packet of the recording (where it lies, how big it is, how long it shows). Those lists were kept in memory and grew all the way to the end: roughly 25 MB per hour at 1080p60 with the mix, more with separate audio tracks, plus a short jump when the clip was finished. They now lie on disk in temporary files that Windows removes when the recording is done, so memory stays the same whether a recording runs ten minutes or ten hours. Clips still save instantly, and recordings that cannot be finished live are still saved from their packets as before.

### Improved (from v2.6.1-fork.1)
- Replay buffer keeps about one clip in memory and moves older footage to the drive: about 330 MB to 128 MB at 1080p60 by default
- Editor memory budget now uses one sixteenth of RAM (1 GB on 32 GB) instead of one eighth (2 GB)
- Playback frame pool and queue cut from 128 MB to 64 MB, and from 96 MB to 64 MB (clips still play smoothly)

**To install:** download `Rewarp-2.6.1-fork.2-windows-x64.zip`, unpack it, and run `Rewarp-Setup-x64.exe` (or run `rewarp.exe` directly). This build is not code-signed. Source code is at [cpaltick/Rewarp](https://github.com/cpaltick/Rewarp).

Credit: Rewarp by [reqonn](https://github.com/reqonn/Rewarp), inspired by [BioBuch/Rewind](https://github.com/BioBuch/Rewind). GPL-3.0 with the extra terms in NOTICE.md.
