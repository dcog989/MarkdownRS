<script lang="ts">
import { openPath } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { _ } from "svelte-i18n";
import Modal from "$lib/components/ui/Modal.svelte";
import { settingsState } from "$lib/stores/settingsState.svelte";
import { showToast } from "$lib/stores/toastStore.svelte";
import type { AppInfo } from "$lib/types/api";
import { callBackend } from "$lib/utils/backend";
import { openExternalUrl } from "$lib/utils/openExternal";
import { saveSettings } from "$lib/utils/settings";
import { onLogLevelChange } from "$lib/utils/settingsHandlers";

interface Props {
  isOpen: boolean;
  onClose: () => void;
  position?: "center" | "top";
}

let { isOpen = $bindable(false), onClose, position = "top" }: Props = $props();

let isChecking = $state(false);
let updateStatus = $state<string | null>(null);
let availableVersion = $state<string | null>(null);
let copyStatus = $state<string | null>(null);
let copyGeneration = 0;
let copyTimer: ReturnType<typeof setTimeout> | undefined;

const LOG_LEVELS = ["trace", "debug", "info", "warn", "error", "off"] as const;
const COPY_STATUS_RESET_MS = 2000;

const WEBSITE = "https://dcog989.github.io/MarkdownRS/";
const REPOSITORY = "https://github.com/dcog989/MarkdownRS";
const RELEASES_PAGE = `${REPOSITORY}/releases`;
const LATEST_RELEASE_PAGE = `${RELEASES_PAGE}/latest`;
const BUG_REPORT_PAGE = `${REPOSITORY}/issues/new`;
const LATEST_RELEASE_API = "https://api.github.com/repos/dcog989/MarkdownRS/releases/latest";

let appInfo = $state<AppInfo>({
  name: "MarkdownRS",
  version: "...",
  install_path: "",
  data_path: "",
  config_path: "",
  cache_path: "",
  logs_path: "",
  os_platform: "",
  can_self_update: false,
});

$effect(() => {
  callBackend("get_app_info", {}, "Settings:AppInfo")
    .then((info) => {
      if (info) {
        appInfo = info;
      }
    })
    .catch(() => {
      // Error handled by bridge
    });
});

const paths = $derived([
  { labelKey: "about.cache", value: appInfo.cache_path },
  { labelKey: "about.config", value: appInfo.config_path },
  { labelKey: "about.data", value: appInfo.data_path },
  { labelKey: "common.install", value: appInfo.install_path },
  { labelKey: "about.logs", value: appInfo.logs_path },
] as const);

function updateLabel(): string {
  if (isChecking) return $_("about.checking");
  if (availableVersion) return $_("about.updateTo", { values: { version: availableVersion } });
  return updateStatus ?? $_("about.checkForUpdates");
}

function copyLabel(): string {
  return copyStatus ?? $_("about.copySystemInfo");
}

async function openFolder(path: string) {
  if (!path) return;
  try {
    await openPath(path);
  } catch {
    showToast("error", $_("about.openFolderFailed"));
  }
}

async function copySystemInfo() {
  const info = await callBackend("get_system_info", {}, "Settings:AppInfo", undefined, {
    report: true,
  });
  if (info === null) return;

  let copied = true;
  try {
    await navigator.clipboard.writeText(info);
  } catch {
    copied = false;
  }

  // A second click starts its own reset, so the first timer cannot hide the
  // second confirmation early.
  const generation = ++copyGeneration;
  copyStatus = copied ? $_("about.systemInfoCopied") : $_("about.copyFailed");
  clearTimeout(copyTimer);
  copyTimer = setTimeout(() => {
    if (generation === copyGeneration) {
      copyStatus = null;
    }
  }, COPY_STATUS_RESET_MS);
}

function stepLogLevel(delta: number) {
  const index = LOG_LEVELS.indexOf(settingsState.logLevel);
  if (index === -1) return;
  const next = LOG_LEVELS[(index + delta + LOG_LEVELS.length) % LOG_LEVELS.length];
  if (!next) return;
  settingsState.logLevel = next;
  saveSettings();
  onLogLevelChange(next);
}

function versionParts(version: string): number[] {
  return version
    .replace(/^v/, "")
    .split(/[.+-]/)
    .slice(0, 3)
    .map((part) => Number.parseInt(part, 10) || 0);
}

function isNewerVersion(candidate: string, current: string): boolean {
  const a = versionParts(candidate);
  const b = versionParts(current);
  for (let i = 0; i < 3; i++) {
    const diff = (a[i] ?? 0) - (b[i] ?? 0);
    if (diff !== 0) return diff > 0;
  }
  return false;
}

async function fetchLatestReleaseVersion(): Promise<string> {
  const response = await fetch(LATEST_RELEASE_API, { headers: { Accept: "application/vnd.github+json" } });
  if (!response.ok) throw new Error(`GitHub release check failed: ${response.status}`);
  const data = (await response.json()) as { tag_name?: string };
  if (!data.tag_name) throw new Error("GitHub release has no tag name");
  return data.tag_name;
}

async function checkForUpdates() {
  if (availableVersion) {
    await openExternalUrl(LATEST_RELEASE_PAGE);
    return;
  }
  if (isChecking) return;
  isChecking = true;
  updateStatus = null;

  try {
    // Non-AppImage Linux installs cannot replace their own binary; report the
    // new version and let the user download it through their package source.
    if (!appInfo.can_self_update) {
      const latest = await fetchLatestReleaseVersion();
      if (isNewerVersion(latest, appInfo.version)) {
        availableVersion = latest.replace(/^v/, "");
      } else {
        updateStatus = $_("about.upToDate");
      }
      return;
    }

    const update = await check();

    if (update) {
      updateStatus = $_("about.downloading", { values: { version: update.version } });
      await update.downloadAndInstall();
      updateStatus = $_("about.restarting");
      await relaunch();
    } else {
      updateStatus = $_("about.upToDate");
    }
  } catch (_err) {
    updateStatus = $_("about.checkFailed");
  } finally {
    isChecking = false;
  }
}
</script>

<Modal bind:isOpen {onClose} {position} title={$_("about.title")}>
  <div class="text-ui flex flex-col items-center gap-3 p-6">
    <img src="/logo.svg" alt={$_("app.logoAlt")} class="about-logo">
    <div class="about-heading flex flex-col items-center">
      <h1 class="about-name text-fg-default text-center font-mono font-bold">{appInfo.name}</h1>
      <p class="about-tagline text-fg-muted">{$_("app.tagline")}</p>
      <p class="about-quote text-center font-mono italic">"{$_("app.quote")}"</p>
    </div>

    <div class="about-facts w-full">
      <div class="about-separator border-t"></div>

      <div class="about-row">
        <span class="text-fg-muted w-16 shrink-0">{$_("about.version")}</span>
        <span class="text-fg-default flex-1 text-left">{appInfo.version}</span>
        <button
          type="button"
          class="btn-base btn-sm btn-outline w-fit shrink-0 whitespace-nowrap"
          onclick={checkForUpdates}
        >
          {updateLabel()}
        </button>
      </div>

      {#each paths as path (path.labelKey)}
        <div class="about-row">
          <span class="text-fg-muted w-16 shrink-0">{$_(path.labelKey)}</span>
          <button
            type="button"
            class="about-link min-w-0 flex-1 text-left"
            title={path.value}
            disabled={!path.value}
            onclick={() => openFolder(path.value)}
          >
            {path.value}
          </button>
        </div>
      {/each}

      <div class="about-row">
        <span class="text-fg-muted w-16 shrink-0">{$_("settings.logLevel")}</span>
        <div class="about-stepper">
          <button type="button" aria-label={$_("about.previousLogLevel")} onclick={() => stepLogLevel(-1)}>‹</button>
          <span class="about-stepper-value">{settingsState.logLevel}</span>
          <button type="button" aria-label={$_("about.nextLogLevel")} onclick={() => stepLogLevel(1)}>›</button>
        </div>
      </div>

      <div class="about-separator border-t"></div>

      <div class="flex justify-center">
        <button type="button" class="btn-base btn-sm btn-outline w-48 whitespace-nowrap" onclick={copySystemInfo}>
          {copyLabel()}
        </button>
      </div>
    </div>

    <div class="flex items-center justify-center gap-4">
      <button type="button" class="about-link" onclick={() => openExternalUrl(WEBSITE)}>
        {$_("about.website")}
      </button>
      <button type="button" class="about-link" onclick={() => openExternalUrl(RELEASES_PAGE)}>
        {$_("about.releases")}
      </button>
      <button type="button" class="about-link" onclick={() => openExternalUrl(BUG_REPORT_PAGE)}>
        {$_("about.reportBug")}
      </button>
    </div>

    <p class="text-fg-muted text-ui-sm text-center">{$_("about.copyright")}</p>
  </div>
</Modal>

<style>
h1,
p {
  margin: 0;
}

.about-logo {
  width: 7rem;
  height: 7rem;
}

.about-name {
  font-size: 28px;
  line-height: 1.1;
}

.about-heading {
  max-width: 24rem;
}

.about-tagline {
  margin: 0.75rem 0;
  text-align: center;
}

.about-facts {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.about-separator {
  margin: 0.75rem 0;
}

.about-row {
  display: flex;
  align-items: center;
  gap: 2rem;
}

.about-quote {
  color: var(--syntax-strong);
}

.about-link {
  overflow: hidden;
  padding: 0;
  color: var(--accent-link);
  line-height: inherit;
  text-overflow: ellipsis;
  text-decoration: underline;
  text-underline-offset: 2px;
  white-space: nowrap;
}

.about-link:hover {
  color: var(--accent-link-hover);
}

.about-link:disabled {
  color: var(--text-secondary);
  text-decoration: none;
  cursor: default;
}

.about-stepper {
  display: flex;
  align-items: center;
  overflow: hidden;
  background: var(--surface-input);
  border: 1px solid var(--border-primary);
  border-radius: 0.25rem;
}

.about-stepper button {
  padding: 0.25rem 0.5rem;
  color: var(--text-secondary);
}

.about-stepper button:hover {
  color: var(--text-primary);
  background: var(--surface-hover);
}

.about-stepper button:focus-visible {
  outline-offset: -2px;
}

.about-stepper-value {
  min-width: 4.5rem;
  color: var(--text-primary);
  font-size: 0.8125rem;
  text-align: center;
}
</style>
