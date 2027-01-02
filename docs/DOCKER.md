# Installation with Docker Compose

Use an x86-64 Linux computer connected to the TV, with a Wayland desktop and PulseAudio-compatible audio (such as PipeWire). If you already self-host with rootful Docker Engine and Compose, skip to the [quickstart](#quickstart).

**Recommended setup:** Mel-Band Roformer on a CUDA-capable NVIDIA GPU for high-quality instrumental preparation. CPU separation and basic playback are available on other hardware.

From a desktop terminal with Git installed, follow the published release installation steps below to download a prebuilt image and run `./install.sh` for guided setup. It saves the selected preset in `.env`, verifies model downloads and starts karaoke. Rerun it to update an existing installation: it keeps and prints each saved setting and asks only for missing ones. Use `./install.sh --reconfigure` to answer every question again. Use `docker compose up -d` and `docker compose down` for later sessions (prefix with `sudo` if required). The manual build from source follows below.

## Install a published release

Choose a version whose four images have finished publishing to GitHub Container Registry. The published `v0.1.0` images remain at `ghcr.io/edorain/karaoke-rewrite`. Future releases use `ghcr.io/edorain/karustoke`. The example installs `v0.1.0`. For subsequent releases, substitute the published version.

```sh
git clone --branch v0.1.0 https://github.com/edorain/karustoke.git
cd karustoke
./install.sh
```

The installer selects one of `vX.Y.Z-basic`, `vX.Y.Z-demucs-cpu`, `vX.Y.Z-demucs-cuda` or `vX.Y.Z-roformer`. It saves the image reference and release Compose override in `.env`. The karaoke service uses the selected image. Once downloaded, ordinary `docker compose up -d` can start the same version offline. Roformer still needs the separately verified upstream model files.

To change versions, stop karaoke while idle, fetch tags, check out the chosen release and rerun the installer:

```sh
docker compose down
git fetch --tags
git switch --detach vX.Y.Z
./install.sh
```

The installer keeps the existing library, settings and selected preset without asking again. To build from the tagged source instead, use `./install.sh --local-build`. Branch checkouts use local builds by default. If a release pull fails, rerun the installer to retry or use the local build option.

### Publish release images

Maintainers publish an unused `vX.Y.Z` Git tag from a reviewed commit. The [release workflow](../.github/workflows/release-images.yml) runs the workspace checks and builds, smoke-tests and publishes the four x86-64 images. Wait for every matrix job to succeed before announcing a release. The repository's GHCR package must be public for anonymous installer pulls. Set its visibility to Public in the package settings on first publication and verify an unauthenticated pull. Keep published version tags fixed and use a new version for subsequent releases.

The Docker build context excludes operator-supplied Roformer checkpoints and configuration. They are downloaded separately by the installer and mounted read-only at runtime.

## Fresh-host installation

1. Log in to the Wayland desktop, connect the TV and confirm that sound works. Connect the host and phones to the same LAN. Keep internet access for the initial image pull or build.
2. Install Git, curl, Docker Engine, Buildx and the Compose plugin. On Arch-based Linux, run:

   ```bash
   sudo pacman -Syu git curl docker docker-buildx docker-compose
   sudo systemctl enable --now docker
   ```

   Other distributions can follow the [Docker Engine](https://docs.docker.com/engine/install/) and [Compose](https://docs.docker.com/compose/install/linux/) instructions.
3. Verify Docker and the desktop sockets from a terminal in the desktop session:

   ```bash
   sudo docker run --rm hello-world
   sudo docker compose version
   test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" && test -S "$XDG_RUNTIME_DIR/pulse/native"
   ```

   The socket check should exit successfully. Continue as your desktop user.

## Quickstart

### Set up the host once

On first installation, clone the repository and create the library and configuration. If you already have the repository, work from its root.

```bash
git clone https://github.com/edorain/karustoke.git
cd karustoke
mkdir -p "$HOME/Music/Karaoke"
cp deploy/docker/example.env .env
ip -br -4 addr
id -u
id -g
printenv XDG_RUNTIME_DIR WAYLAND_DISPLAY
```

Copy some MP4s into the song directory and edit `.env` with these values.

| Variable | Value |
|---|---|
| `KARAOKE_LAN_IP` | Host IPv4 address on the phones' network |
| `KARAOKE_LIBRARY_ROOT` | Absolute path to the song directory |
| `KARAOKE_UID`, `KARAOKE_GID` | Output of `id -u` and `id -g` |
| `KARAOKE_RUNTIME_DIR`, `KARAOKE_WAYLAND_DISPLAY` | Output of `printenv` above, in order |
| `KARAOKE_MPV_SCREEN` | Optional TV output name, e.g. `HDMI-A-1` |

The configured UID and GID need write access to the library and song parent directories for downloads, renames and settings. Playback uses mpv with read-only Wayland and audio socket mounts.

If the native karaoke server is running, stop it before using the default ports. `KARAOKE_GUEST_PORT` and `KARAOKE_HOST_PORT` can select alternate ports. The container runs on its own Docker network, `10.187.87.0/24` with the bridge `karustoke0`. If `docker compose up` reports that the address pool overlaps another network, set `KARAOKE_DOCKER_SUBNET` and `KARAOKE_DOCKER_GATEWAY` (the range's first address) in `.env`.

### Build once, run offline

For the recommended full experience, follow the [Roformer setup](#enable-offline-instrumental-preparation) after editing `.env`, then return to [Join and verify](#join-and-verify). For basic playback without vocal separation, run:

```bash
docker compose config --quiet
docker compose build karaoke
docker compose up --no-build
```

Prefix Compose commands with `sudo` if required. The containers use the desktop UID and GID from `.env`. The first build needs internet. To transfer the image to another host, use `docker save -o karaoke.tar karaoke:local` on the builder and `docker load -i karaoke.tar` on the target.

Startup and local playback work offline. YouTube search and downloads need internet. The image includes yt-dlp, Node.js and FFmpeg. See [download checks](manual-checks.md#phase-2-compose-download-check).

### Join and verify

1. Scan the fullscreen TV QR or open the complete **Guest join URL** printed at startup. If mpv cannot open the TV, use `http://127.0.0.1:8788/tv` on the host. The idle screen returns automatically after playback.
2. Open **your name ⌄ → Show Host controls** on an admitted phone to manage the queue and library. **Return to Guest mode** keeps the same singer identity. Direct Host bookmarks use `/host` on the LAN or `http://127.0.0.1:8788/` locally.
3. Keep the invitation private. Every admitted participant can administer the session over the trusted LAN. Browsers reconnect using their stored token, and a restart requires a fresh invitation. For detached startup, retrieve the invitation with `docker compose logs --no-log-prefix karaoke`. Set `KARAOKE_STARTUP_QR=false` to disable the terminal banner. Set `KARAOKE_STREAK_ENABLED=false` to turn off singer streaks (STK06).
4. To keep Host controls for the people who know a PIN, set `KARAOKE_HOST_PIN=2580` (4 to 12 digits, your own) in `.env` and restart. Show Host controls then asks for it once per phone each session. Leave it empty for no PIN. The local Host controls at `http://127.0.0.1:8788/` never ask ([ADR 0018](adr/0018-optional-host-pin.md)).

With the default ports and the example LAN address, check the running deployment from the host with:

```bash
sh deploy/docker/check.sh http://192.168.1.20:8787 http://127.0.0.1:8788
```

Use the actual LAN address and ports from `.env`. Complete the [offline TV and two-phone checklist](manual-checks.md#offline-tv-and-two-phones) from the fullscreen idle step. Verify with UFW enabled and without adding a guest-port allow rule. To end a session from the focused fullscreen TV, click **Exit** or press **Esc** on the idle QR screen. During a song, press **Esc**, then **Y** to confirm or **Esc** or **N** to cancel. The local browser TV page supports the same idle and confirmed-playback exit behavior. The server shuts down and its container stops. The desktop returns and the Compose service remains stopped. Use `docker compose up -d` to start a fresh session or `docker compose down` to remove the stopped containers and network.

## Enable offline instrumental preparation

Mel-Band Roformer is the recommended preset. Use HTDemucs for CPU separation or as an alternative CUDA model.

For NVIDIA GPU preparation, install the driver for your GPU and Linux distribution and verify it with `nvidia-smi`. Install the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html) (on Arch, `sudo pacman -S nvidia-container-toolkit`), then configure rootful Docker:

```bash
sudo nvidia-ctk runtime configure --runtime=docker
sudo systemctl restart docker
sudo docker run --rm --gpus all ubuntu:24.04 nvidia-smi
```

Use the CPU preset below if you want to run without an NVIDIA GPU.

### Mel-Band Roformer (preferred on CUDA)

Requires CUDA. On the reference RTX 3050 Ti Laptop GPU, a four-minute song took about 85 seconds and PyTorch reserved up to 3 GiB. Each job has a ten-minute deadline.

Create an existing model directory outside the library, and place these two files in it. The container mounts it read-only. The checkpoint is supplied by the operator because its repository does not specify redistribution terms.

| File | SHA-256 |
|---|---|
| `mel_band_roformer_instrumental_becruily.ckpt` | `a8da6632a1c25efb1c9be783ce9ea367d226d4b918cd6c3717c8b1d7a396041d` |
| `config_mel_band_roformer_instrumental_becruily.yaml` | `a222235643d329817a1123d82d8eb38392d919e90ed597e053de49c092d3b442` |

Both verified files from the local listening study are in `target/separation-quality-study/models/`. Alternatively obtain the checkpoint from [Becruily's model repository](https://huggingface.co/becruily/mel-band-roformer-instrumental/tree/1bbef42) and the matching named YAML from the [Audio Separator model-configs release](https://github.com/nomadkaraoke/python-audio-separator/releases/tag/model-configs). Verify both digests before use. Set `KARAOKE_ROFORMER_MODEL_DIR` and `KARAOKE_SEPARATOR_CACHE_DIR` in `.env` to their absolute host paths. Use a writable cache directory for the container UID/GID. Keep the internet available for the image build, then start the stack with this configuration when playback is idle.

```bash
docker compose -f compose.yaml -f compose.instrumentals.roformer.yaml up -d --build
```

Use the same Compose arguments for future starts and restarts. Verify CUDA and the local assets in the running container with:

```bash
docker compose -f compose.yaml -f compose.instrumentals.roformer.yaml exec -T karaoke \
  /usr/local/bin/karaoke-roformer --check
```

The helper checks both hashes and loads the model locally during readiness checks. Missing assets, a failed check, or unavailable CUDA leave instrumental preparation unavailable. The helper cannot download models during preparation. Its cache key differs from HTDemucs, so the first scan retires obsolete cached instrumentals and prepares the library with the selected model. For CPU deployments, use the HTDemucs preset below.

### HTDemucs (CUDA or CPU)

The base image leaves instrumental preparation disabled. The HTDemucs override packages the pinned model and defaults to CUDA 12.6 with Compose `gpus` support. Create a writable cache directory outside the library and set `KARAOKE_SEPARATOR_CACHE_DIR` to its absolute path in `.env`. Build online, while idle, because replacing the container resets the queue.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml up -d --build
```

Use the same `-f` arguments for later starts and restarts. To confirm the running container can see the GPU, run the command below. The CUDA build disables instrumental preparation if PyTorch cannot access CUDA.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml exec -T karaoke \
  /opt/karaoke-demucs/bin/python -c 'import torch; print(torch.cuda.get_device_name())'
```

For an explicit CPU deployment, include the CPU override after the instrumental file when building, starting or restarting. The CPU preset uses four math threads at lower scheduling priority than playback.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml -f compose.instrumentals.cpu.yaml up -d --build
```

The [phone and TV walkthrough](manual-checks.md#phase-2-instrumental-preparation-on-the-tv-and-phone) checks the running deployment.

The worker starts preparing the library on startup and gives the current and queued songs first chance at the next open slot. To set a different FLAC storage budget, specify `KARAOKE_SEPARATOR_CACHE_BYTES` in `.env`. The default is 2 GiB. Allow up to 1 GiB more for the helper’s temporary PCM files while a job runs. When the limit is reached, the library sweep stops. A song that is played or queued still gets an instrumental: the server removes the instrumentals of songs that are neither playing nor queued, never-sung first and then sung longest ago, until it fits. Other songs show **Instrumental made when queued**, host Library says the cache is full, and the log has a WARN line naming the setting. Raise the budget and recreate the container to keep more.

To cap the song library itself, set `KARAOKE_LIBRARY_LIMIT_GB` in `.env`. Past it, host Library lists the least-sung songs that are not playing or queued, and the host picks which to delete. Nothing is deleted automatically, and a deleted song has to be downloaded again. Host **Rescan** retries failed songs and checks whether space has opened. The first scan after a model or settings change retires the previous model's cached results.

## Split hard titles with a local model

Some video titles follow no pattern the title rules know, so the Songs page shows them with no artist. To have a local model split those titles, add the address of an Ollama server to `.env`, then run `./install.sh` or `docker compose up -d` again:

```bash
KARAOKE_OLLAMA_URL=http://omanja:11434
# Optional; qwen3:8b is used when this is left out.
KARAOKE_OLLAMA_MODEL=qwen3:8b
```

The karaoke container runs on its own Docker network, so `127.0.0.1` inside it is the container, not this machine. For an Ollama server on the same machine, use `http://host.docker.internal:11434`, which Compose points at the network gateway. That needs Ollama listening beyond loopback (`OLLAMA_HOST=0.0.0.0`) and, with UFW on, an allow rule for the Karustoke network only, such as `sudo ufw allow in on karustoke0 to any port 11434 proto tcp`. A name such as `omanja` works when Docker's DNS resolves it, and is subject to the same firewall rule when it points at this machine. To test an address from the container, run `docker compose exec karaoke curl --max-time 3 http://host.docker.internal:11434/api/version`, with your address in place of `http://host.docker.internal:11434`. Pull the model on that server first with `ollama pull qwen3:8b`. The parser is off when `KARAOKE_OLLAMA_URL` is unset or empty.

It asks about one title at a time, only for titles the rules left unsure and that neither a host's Edit nor `YouTube` named, and only while no download runs or waits and no instrumental is being made. Each request asks Ollama to unload the model when it answers, so the GPU is free for vocal separation. An answer shows only when its artist and song name are both written in the title, so the model cannot invent or translate a name; a host's Edit still wins. Answers are kept in `.karaoke-parsed-titles-v1` in the song library, and an unreachable server pauses the parser for 15 minutes. Look for `local title parser` in the logs. The host Library shows what it has done, marks its guesses "AI guess", and has Pause AI titles; Edit has Ask the AI again for one song.

## Change limits and timings

The server has a few limits and timings a host may want to change, such as how far guests can move the video, the tempo range, the pause between YouTube requests or how long the TV shows a notice. `deploy/docker/example.env` lists every one with its default, commented out. To change one, copy its line into `.env`, remove the `#` and set the value, then run `docker compose up -d` again:

```bash
# Let guests speed songs up to one and a half times.
KARAOKE_TEMPO_MAX=150
```

Every value is a whole number. A setting left out of `.env`, or left empty, keeps its default. An out-of-range value stops the server at startup with a message naming the setting and its range; the widest limits are ±30 s for video timing, ±12 semitones and 50 to 200 percent tempo. Lyric timing has no setting: it goes as far either way as the playing song is long, so the lyrics never all fall before or after it. The phone pages read the limits from the server, so their buttons stop where the server does.

## Change the wording

Most of what the phones and the TV say can be changed with one file, without a new build. On the host phone, open About and, under Setup, tap **Download wording file**. It holds every line, each commented out with `#`. Save it as `karustoke-wording.toml` in the song library folder, remove the `#` in front of each line you want to change, change the text on the right of `=`, and run `docker compose restart karaoke`:

```toml
[en]
"Thanks for singing" = "That's a wrap"
"Up next: {name}" = "{name}, you're up next"
```

Keep the left side exactly as it is, and keep slots such as `{name}`. A line you get wrong keeps its built-in text, and Setup lists it. The TV reads `[en]` only. To keep the file elsewhere, set `KARAOKE_WORDING_FILE` in `.env` to its path inside the container.

## Logs

`docker compose logs --since 10m --tail 200 karaoke` shows recent activity from the server. The startup banner goes to stdout and the server's `tracing` events go to stderr. Compose includes both streams. In listener events, `origin` is the browser address and `bind_address` is the socket the server opened inside the container.

- Use INFO for startup and shutdown, library scan totals, and download start and finish. Use WARN for recoverable problems such as a failed song or scan, and ERROR when the service cannot start or continue.
- Keep command outcomes and connection details at DEBUG for troubleshooting. Include stable IDs and the revision where applicable so a queue incident can be traced across the actor and player. Leave tokens, raw WebSocket payloads, and download URL query strings out of logs. Review filenames and LAN addresses before sharing logs. Remove the private invitation URL and startup QR from any shared log excerpt.
- For a long-running deployment, configure Docker log rotation so logs have a bounded disk footprint. Collect the relevant time window from the server when reporting a join or playback failure.

## Which build is running

The image build reads the checkout's Git history, so a build from `main` calls itself `0.1.0+87 · 15f4519` (87 commits after `v0.1.0`) and a release image `0.1.0`. The `karustoke started` line at the top of the log names it, and so do About on the phones and the bottom-right corner of the TV's idle screen and exit card. A build from a folder without `.git`, such as a downloaded archive, calls itself `dev · commit unknown`; rebuild from the Git checkout to see the commit. For a bug report, the host's About sheet has Copy details, and Show build on screenshots puts the build and the time at the top of every screen on that phone.

## Network layout

Karustoke runs as one container on its own bridge network ([ADR 0017](adr/0017-one-container-network.md)). Inside the container the guest listener binds `0.0.0.0:8787` and the local Host listener `0.0.0.0:8788`. Compose publishes the guest port on `KARAOKE_LAN_IP` only, and the Host port on this machine's `127.0.0.1` only. Docker's published ports pass UFW without an allow rule, so phones join with the firewall on.

Docker hands a connection to the published loopback port to the container from the network gateway, `KARAOKE_DOCKER_GATEWAY` (`10.187.87.1` by default). Compose passes that address to the server as `KARAOKE_HOST_GATEWAY`, and the Host listener treats loopback and that one address as this machine. A LAN device that routes to the container's address keeps its own address and is refused, and so is any other container. The Host and Origin header checks are unchanged, so the local Host page, TV routes, the TV Exit and diagnostics still answer only `http://127.0.0.1:${KARAOKE_HOST_PORT}` on this machine. Both Guest and authenticated Host mode use the published LAN origin under [ADR 0015](adr/0015-session-invitation-authority.md). The LAN WebSocket endpoints are `/ws` for Guest and `/host/ws` for Host. The latter requires an existing participant token to grant Host.

mpv reaches the desktop through the mounted Wayland and PulseAudio sockets, which are files and work the same on any network. Downloads go out through Docker's network address translation.

An installation from before this layout ran two relay containers, `guest-socket` and `guest-publish`. `./install.sh` and `docker compose up -d --remove-orphans` remove them; a plain `docker compose up` leaves them holding the LAN port.

## Remembered video timing

Video timing offsets are stored in `.karaoke-video-timing-v1` in the mounted song library. The existing writable `/songs` bind mount preserves the settings across container replacements. Back up this file with the library if you want to retain the adjustments. The server logs errors when the settings cannot be saved.
