# Spike 2: Mica / Acrylic in Tauri 2 (throwaway)

Not part of the app. To re-run it from the repo root:

    git apply tools/spikes/mica/spike2-mica.patch
    npx tauri dev --config tools/spikes/mica/tauri.mica.json
    git checkout -- src-tauri/src/lib.rs src/routes/+page.svelte

The patch adds a `spike_set_effect` command and a test page with Mica, Tabbed, Acrylic and none buttons; the config overlay makes the window transparent. Findings: `docs/research/2026-12-04-m0-spikes.md` §2.
