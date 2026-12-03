<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  let version = $state("");

  $effect(() => {
    invoke<string>("app_version").then((v) => (version = v));
  });
</script>

<!-- Placeholder until M5 builds the real UI from the approved prototype (docs/milestones.md). -->
<main>
  <h1>WinRice</h1>
  <p>{version}</p>
</main>
