# Auto-update feed contract (Release Agent)

Frozen from day one so clients can be built against it before the publishing
pipeline exists. All platforms poll one JSON feed.

## Feed shape (`update.json`)

```json
{
  "schema_version": 1,
  "channel": "stable",
  "latest": {
    "version": "0.2.0",
    "notes_url": "https://.../releases/0.2.0",
    "pub_date": "2026-01-01T00:00:00Z",
    "artifacts": {
      "windows-x64":  { "url": "https://.../cc-clash-0.2.0-x64.msix",  "sha256": "…", "size": 0 },
      "macos-universal": { "url": "https://.../cc-clash-0.2.0.dmg",    "sha256": "…", "size": 0 },
      "android-arm64": { "url": "https://.../cc-clash-0.2.0.apk",       "sha256": "…", "size": 0 },
      "ios":          { "url": "itms-apps://…",                         "sha256": null, "size": 0 }
    }
  },
  "minimum_supported": "0.1.0"
}
```

## Rules

- `schema_version` is bumped only on breaking feed changes.
- Clients compare `latest.version` (semver) to their own; `minimum_supported`
  drives forced-update prompts.
- `sha256` is verified before applying a desktop update. iOS routes to the App
  Store (no self-update).
- Channels: `stable`, `beta`. The client picks a channel; each has its own feed.

## Known limitations (Phase 1)

No feed is published yet; signing/notarization/store credentials are not
configured. This document is the contract the client and the (stubbed)
`release.yml` pipeline both target.
