---
name: ship-quest
description: Ship a new build of the Quest 3 app to the testers on the Meta Horizon Store's ALPHA channel: check it matches the live server, build the signed store APK, upload it, and invite testers. Use when the user asks to ship, publish, upload or release the Quest app, or to send friends a new Quest build.
---

# Shipping the Quest app to the store's ALPHA channel

The app is "Ragnarok" (`com.ragnarok.quest`) on the Meta Horizon Store. Friends invited to its ALPHA
channel install it from their library ("My Preview Apps") and get each upload as an update. What
`--store` does and why is in [docs/QUEST.md](../../../docs/QUEST.md#shipping-to-the-store). Work in this order.

## 1. Match the live server

The app joins only a server of the same protocol and rules (`PROTOCOL_VERSION`, `sim::RULES`), so
the build must be of the commit the live server runs, or of one that changes nothing in `crates/shared`,
`crates/sim` or `crates/server` since it:

```sh
set -a; . ./.env.local; set +a
ssh "$SSH_USER@$SSH_HOST" 'docker ps --filter name=^ragnarok$ --format "{{.Image}}"'   # ragnarok:<commit>
git diff --stat <live commit> HEAD -- crates/shared crates/sim crates/server
```

If those crates changed, deploy HEAD first (AGENTS.md's "Deploying"), and ask before deploying.

## 2. Commit

`--store` refuses a tree with changes: the version code is `git rev-list --count HEAD`, so each
upload is a commit's and higher than the last. Commit only what the user asked to ship.

## 3. Build and upload

```sh
set -a; . ./.env.local; set +a
scripts/quest-run.sh --store --server "$TARGET_DOMAIN" --upload --notes "What changed, one line"
```

It builds `target/quest/ragnarok-store.apk`, not debuggable, target SDK 34, signed with the release
key, and uploads it to ALPHA for teens and adults with Meta's `ovr-platform-util`
(`target/quest/cache/ovr-platform-util`). Leave out `--upload` to build only; the user can then
upload the APK on the Developer Dashboard (the app → Distribution → Builds → Upload, channel ALPHA).

Check the APK if in doubt (build tools under `/opt/homebrew/share/android-commandlinetools/build-tools/<newest>`):
`aapt2 dump badging <apk>` shows `versionCode`, `targetSdkVersion:'34'` and no `debuggable`;
`apksigner verify --print-certs <apk>` shows `CN=Ragnarok`, never "Android Debug".

## 4. Testers

Testers are managed only on the dashboard, not from the CLI: the app → Distribution → Release
Channels → ALPHA, by Meta account email or the channel's invite link (200 at most). Already invited
testers need nothing: the upload reaches them as an update.

## What it needs, and traps

- **`.env.local`**: `APP_ID`, `APP_SECRET` (dashboard → API), `QUEST_KEYSTORE`
  (`~/.android/ragnarok-release.jks`), `QUEST_KEYSTORE_PASS`, `QUEST_KEY_ALIAS`. Never print them.
- **The release key is irreplaceable.** Every upload must be signed with it; never make a new one.
  If it is missing, stop and ask the user for their backup.
- **`ovr-platform-util` missing** (`target/` was cleaned): it is Meta's Mac download, linked from
  developers.meta.com/horizon/downloads/package/platform-utils-cli-osx/; put it in
  `target/quest/cache/` and `chmod +x` it.
- **An upload refused for an agreement** (Meta's message may be in Swedish) means the organisation
  must accept a document on the dashboard's legal documents page. Only the user can sign it: stop
  and give them the link the error names.
- **The store APK cannot install over a sideloaded dev build** (`scripts/quest-run.sh` signs with
  the debug key): the user tests the store build by installing it from ALPHA, after uninstalling the
  dev build, which also deletes its fetched world.
- **targetSdk** must stay 34 (`crates/quest/android/AndroidManifest.xml`); `excludeFromRecents` true.
