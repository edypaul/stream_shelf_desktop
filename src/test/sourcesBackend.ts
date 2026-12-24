// Shared fixtures and a mockIPC backend for the Sources UI tests (specs/002-catalog-ingestion).
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type {
  ChannelDetail,
  ChannelHealthUpdate,
  ChannelSummary,
  ImportReport,
  ScanStatus,
  ScanSummary,
  Settings,
  SourceSummary,
} from "../lib/tauri";

export const NOW = new Date().toISOString();

export function makeReport(overrides: Partial<ImportReport> = {}): ImportReport {
  return {
    importedAt: NOW,
    fileName: "free-tv.m3u",
    totalEntries: 22,
    added: 11,
    updated: 0,
    unchanged: 0,
    removed: 0,
    duplicatesCombined: 1,
    skipped: [
      { reason: "missing_stream_url", count: 6 },
      { reason: "unsupported_scheme", count: 4 },
    ],
    skippedEntries: [
      { line: 42, reason: "missing_stream_url" },
      { line: 57, reason: "unsupported_scheme" },
    ],
    skippedEntriesTruncated: true,
    replacedCharacters: 0,
    ...overrides,
  };
}

export function makeSource(overrides: Partial<SourceSummary> = {}): SourceSummary {
  return {
    id: "src_1",
    displayName: "Home",
    fileName: "free-tv.m3u",
    format: "user_m3u",
    enabled: true,
    channelCount: 11,
    createdAt: NOW,
    lastImportedAt: NOW,
    lastReport: makeReport(),
    kind: "file",
    catalogDisplay: null,
    lastRefreshAt: null,
    lastRefreshError: null,
    healthTotals: { healthy: 0, degraded: 0, unavailable: 0, unknown: 11 },
    attribution: null,
    hasTerms: false,
    termsHost: null,
    guideOffer: null,
    ...overrides,
  };
}

export function makeChannel(i: number, overrides: Partial<ChannelSummary> = {}): ChannelSummary {
  return {
    id: `ch_${i}`,
    name: `Channel ${i}`,
    quality: null,
    notes: [],
    countryCode: null,
    countryName: null,
    languages: [],
    genres: ["other"],
    healthStatus: "unknown",
    lastCheckedAt: null,
    healthReason: null,
    failureKind: null,
    cannotPlay: null,
    ...overrides,
  };
}

export function makeDetail(channel: ChannelSummary, source: SourceSummary): ChannelDetail {
  return {
    ...channel,
    originalName: `${channel.name} [orig]`,
    groupTitle: "News",
    epgId: "chan.es",
    streamHost: "https://streams.example.com",
    sourceId: source.id,
    sourceName: source.displayName,
    sameStreamSourceCount: 1,
    createdAt: NOW,
    updatedAt: NOW,
    nextCheckAt: NOW,
    recentChecks: [],
    sources: [
      {
        sourceId: source.id,
        sourceName: source.displayName,
        attribution: "User-provided",
        userProvided: true,
      },
    ],
    hasLogo: false,
  };
}

export const SETTINGS: Settings = {
  scanOnStartup: true,
  cacheTtlHours: 24,
  maxConcurrentChecks: 8,
  networkTimeoutSecs: 10,
  keepPlaybackHistory: true,
  // Acknowledged, so the first-scan notice does not cover pages under test.
  scanNoticeAcknowledged: true,
  showChannelLogos: false,
  playerVolume: 100,
  playerMuted: false,
};

export type Call = { cmd: string; args: Record<string, unknown> };
type Handler = (args: Record<string, unknown>) => unknown;

/** Mock every command the Settings and channel pages call; `handlers` override per command. */
export function mockSourcesBackend(handlers: Partial<Record<string, Handler>> = {}) {
  const calls: Call[] = [];
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args: a });
      const handler = handlers[cmd];
      if (handler) return handler(a);
      switch (cmd) {
        case "get_settings":
          return SETTINGS;
        case "list_sources":
          return [];
        default:
          return null;
      }
    },
    // `listen`/`emit` work in tests, so events can be sent with `emitScanStatus` etc.
    { shouldMockEvents: true },
  );
  return calls;
}

export function makeScanSummary(overrides: Partial<ScanSummary> = {}): ScanSummary {
  return {
    startedAt: NOW,
    endedAt: NOW,
    trigger: "manual",
    outcome: "finished",
    checked: 2100,
    healthy: 1820,
    degraded: 90,
    unavailable: 190,
    catalogsRefreshed: 0,
    catalogsFailed: 0,
    ...overrides,
  };
}

export function makeScanStatus(overrides: Partial<ScanStatus> = {}): ScanStatus {
  return {
    state: "idle",
    trigger: null,
    phase: null,
    startedAt: null,
    due: 0,
    checked: 0,
    healthy: 0,
    degraded: 0,
    unavailable: 0,
    notice: null,
    lastScan: null,
    ...overrides,
  };
}

export const running = (overrides: Partial<ScanStatus> = {}) =>
  makeScanStatus({
    state: "running",
    trigger: "manual",
    phase: "checking",
    startedAt: NOW,
    due: 2100,
    checked: 340,
    ...overrides,
  });

/** Send `scan-status` as the backend would (contracts/events.md). */
export const emitScanStatus = (status: ScanStatus) => emit("scan-status", { v: 1, status });

/** Send one `channel-health-updated` batch. */
export const emitHealth = (updates: ChannelHealthUpdate[]) =>
  emit("channel-health-updated", { v: 1, updates });

export const called = (calls: Call[], cmd: string) => calls.filter((c) => c.cmd === cmd);

/** The most recent call of `cmd`, if any. */
export function lastCall(calls: Call[], cmd: string): Call | undefined {
  const matching = called(calls, cmd);
  return matching[matching.length - 1];
}

/** A promise plus its resolver, for holding a command open. */
export function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}

/** The box that holds a heading, e.g. the "Last import" panel. */
export function sectionOf(heading: HTMLElement): HTMLElement {
  const box = heading.parentElement;
  if (!box) throw new Error("heading has no parent");
  return box;
}
