# Contract: Tauri Commands (Phase 1)

Transport: `invoke(name, args)` from `@tauri-apps/api/core`, called **only** through wrappers in
`src/lib/tauri.ts`. Payload types are generated from Rust into `src/lib/bindings/` (ts-rs).
JSON uses camelCase. No events are emitted in this phase.

## Shared types

```ts
type Settings = {
  scanOnStartup: boolean;
  cacheTtlHours: number;        // 1–168
  maxConcurrentChecks: number;  // 1–32
  networkTimeoutSecs: number;   // 2–60
  keepPlaybackHistory: boolean;
};

type SettingsPatch = Partial<Settings>;

type SettingKey = keyof Settings; // generated as a string-literal union from Rust enum SettingKey

type DataStoreState =
  | { state: "ready" }
  | { state: "error"; code: "data_store_corrupt" | "data_store_too_new"
                         | "data_dir_unwritable" | "migration_failed";
      message: string };

type AppStatus = {
  appVersion: string;
  schemaVersion: number | null;   // Rust Option<u32> (never i64 → bigint)
  supportedSchemaVersion: number; // Rust u32
  dataStore: DataStoreState;
  dataDir: string;
};

type AppError = {
  code: "validation" | "data_store_unavailable" | "internal";
  message: string;   // plain language, safe to display
  field?: SettingKey; // omitted (not null) unless code = "validation"; Rust #[ts(optional)]
};
```

Every command rejects with `AppError` on failure.

## get_app_status

- **Args**: none
- **Returns**: `AppStatus`
- **Never fails** when the data store is in error — the error is reported inside
  `dataStore`, so the UI can render the error screen.

## get_settings

- **Args**: none
- **Returns**: `Settings` (defaults substituted for missing/invalid stored keys)
- **Errors**: `data_store_unavailable` if `dataStore.state = "error"`.

## update_settings

- **Args**: `{ patch: SettingsPatch }`
- **Returns**: `Settings` — the full, persisted settings after the update
- **Behavior**: merge patch over current settings → validate → write changed keys in one
  transaction. Nothing is written if validation fails.
- **Errors**:
  - `validation` with `field` and a message naming the allowed range, e.g.
    `"Network timeout must be between 2 and 60 seconds."`
  - `data_store_unavailable`, `internal`

## reset_settings

- **Args**: none
- **Returns**: `Settings` (all defaults, persisted)
- **Errors**: `data_store_unavailable`, `internal`

## Compatibility

New fields may be added to these types in later phases; fields are never removed or renamed
without a constitution-compliant migration of the contract (documented in that phase's plan).
