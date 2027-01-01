Lighter memory use for recording and the editor. Same features, same video quality.

**This is a changed version of Rewarp**, a fork by cpaltick based on [reqonn/Rewarp](https://github.com/reqonn/Rewarp). All credit for Rewarp goes to reqonn, BioBuch and contributors.

### Improved
- Replay buffer keeps about one clip in memory and moves older footage to the drive: about 330 MB to 128 MB at 1080p60 by default
- Editor memory budget now uses one sixteenth of RAM (1 GB on 32 GB) instead of one eighth (2 GB)
- Playback frame pool and queue cut from 128 MB to 64 MB, and from 96 MB to 64 MB

**To install:** download `Rewarp-2.6.1-fork.1-windows-x64.zip`, unpack it, and run `Rewarp-Setup-x64.exe` (or run `rewarp.exe` directly). This build is not code-signed. Source code is at [cpaltick/Rewarp](https://github.com/cpaltick/Rewarp).

Credit: Rewarp by [reqonn](https://github.com/reqonn/Rewarp), inspired by [BioBuch/Rewind](https://github.com/BioBuch/Rewind). GPL-3.0 with the extra terms in NOTICE.md.
