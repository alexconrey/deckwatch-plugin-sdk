# Changelog

All notable changes to this crate. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows semantic versioning within 0.x: a minor bump (0.9 → 0.10) may break plugins, and a patch bump doesn't, except that from 0.10.2 a patch can add a struct field, which breaks a struct literal that names every field (use `..Default::default()`).

"Wire" means the JSON exchanged with deckwatch; "source" means Rust code that uses these types. Plugins pin the SDK by tag (`tag = "vX.Y.Z"`), so each section below corresponds to a git tag.

## [0.10.3] - Unreleased

### Documentation

- What deckwatch `main` does with `ResourceProvisionResult.wants_service_accounts` since [deckwatch#431](https://github.com/alexconrey/deckwatch/pull/431) (`bffb364`, not yet released): it creates each ServiceAccount before applying `kubernetes_resources`, on submit, refresh and re-poll, and reports failures as `plugin.k8s_apply_failed` events. It also creates `apply()`'s `wants_service_account` before the plugins' objects, and reports its failures. README (the type reference, provisioning, `wants_service_account`), rustdoc and CLAUDE.md.
- README, "Testing": pin deckwatch-plugin-harness v0.1.1. It reads plugin output with this SDK's v0.10.2 types, so a plugin's tests see its `skills`; v0.1.0 drops them.
- Rustdoc: the comments that said a type or field "Mirrors `deckwatch::plugins::…`" now say deckwatch v0.7.0 has its own copy, and deckwatch `main` re-exports the SDK's type (deckwatch#434).
- Never ask for the `default` ServiceAccount. deckwatch 0.7.0 would put a `WantsServiceAccount`'s `irsa_role_arn` on it, which reaches every pod that names no ServiceAccount. deckwatch `main` refuses it since [deckwatch#438](https://github.com/alexconrey/deckwatch/pull/438) (`3d75b94`, not yet released): a request for it, from `apply()` or `provision()`, and a raw `v1` ServiceAccount named `default` in `kubernetes_resources`, in any namespace, each become a `plugin.policy_rejected` error event. README (the type reference, `wants_service_account`, `kubernetes_resources`, provisioning) and rustdoc.

## [0.10.2] - 2026-12-01

0.10.2 lets plugins contribute Agent Skills (`PluginMetadata.skills`), and lets `provision()` ask the host for ServiceAccounts (`ResourceProvisionResult.wants_service_accounts`). No deckwatch release reads either yet. It is wire-compatible with 0.10.1 in both directions. It's the first release in which a new struct field is a patch-level change: a plugin that builds `PluginMetadata` or `ResourceProvisionResult` with a literal naming every field needs `..Default::default()` or the new field when it moves to this tag. Of the nine live deckwatch plugins, only deckwatch-plugin-example does.

### Added (wire)

- **`ResourceProvisionResult.wants_service_accounts`**: ServiceAccounts for the host to create or patch, one per pod identity a resource needs (for example the application's IRSA account and a bootstrap Job's). It replaces raw `ServiceAccount` objects in `kubernetes_resources`, so ServiceAccounts are managed by the host rather than by plugins. A host that reads it creates them before it applies `kubernetes_resources`, and binds no pod to them: the application's pods still get theirs from `apply()`'s `wants_service_account`. No deckwatch release reads it yet: 0.7.0 ignores the field and creates nothing. Empty is left out of the JSON.
- **`PluginMetadata.skills`** (#36): the [Agent Skills](https://agentskills.io/specification) a plugin contributes, for a host to serve to AI agents over MCP while the plugin is enabled. Each `PluginSkill` is a `name` and its `SkillFile`s (a `path` and its text `content`), `SKILL.md` included, embedded when the plugin is built. Empty is left out of the JSON, older readers ignore the field, and a partial entry still parses. No deckwatch release reads it yet: 0.7.0 and v0.6.7 ignore it (deckwatch#430). With it:
  - `include_skill!`, which builds a `PluginSkill` from a skill directory in the plugin crate, embedding `SKILL.md` and the files you list with `include_str!`; and `PluginSkill::new`, `PluginSkill::with_file` and `SkillFile::new`;
  - the `skills` module, with the rules for skills: `PluginSkill::validate`, `skills::validate` (a plugin's whole list) and `PluginMetadata::validate_skills` return every rule broken as a `skills::SkillError`. Also `skills::is_valid_name` and the limits, among them 512 files, 100 KB per file, 400 KB per skill and 1 MB for all of a plugin's skills. The frontmatter check is a small parser of its own, not a YAML parser; the host that serves the skill has the final say.

### Changed (source)

- `ResourceProvisionResult` gains `wants_service_accounts`, so a struct literal of it that names every field needs the new field, or `..Default::default()`.
- `PluginMetadata` gains `skills`, so a struct literal of it that names every field needs the new field, or `..Default::default()`.

### Versioning

- From this release, a new public struct field is a patch-level change, by the maintainer's decision. Plugins build the SDK's structs with `..Default::default()` and pin the SDK by tag, so only a struct literal that names every field needs updating when it moves to the new tag. Such fields are listed under "Changed (source)". `Cargo.toml` configures `cargo semver-checks` to match.

### Documentation

- README, "Testing": running the built plugin through deckwatch-plugin-harness, deckwatch's plugin runtime as a library.
- README, "Agent Skills": writing a skill, with an example; `include_skill!`; the rules; and what a host that serves skills should do. The type reference gains `PluginSkill`, `SkillFile` and `PluginMetadata.skills`.

## [0.10.1] - 2026-12-01

0.10.1 makes the types read plugin output as leniently as deckwatch does, adds deckwatch 0.7.0's `plugin.fields_released` code, and documents deckwatch v0.7.0's host behaviour. It is wire- and source-compatible with 0.10.0: plugins don't need to change anything.

### Fixed (wire)

- **`McpTuningField.description` and the three fields of `KubernetesObjectRef` may be missing**, and read as empty, as deckwatch reads them (`description` since deckwatch added `McpTuningField`, in v0.6.4; `KubernetesObjectRef` since it arrived, in 0.7.0). SDK 0.10.0 required them, so code that reads plugin output with the SDK's types rejected output deckwatch accepts: a whole `metadata()` over one tuning field without `description`, and an event, or a whole deprovision result, over one object reference with a missing key. Plugins built on the SDK always send all of these keys, so they aren't affected. Found by deckwatch-plugin-harness, which runs plugins with deckwatch's runtime and these types.

### Added

- `telemetry::code::FIELDS_RELEASED` (`plugin.fields_released`): the host code deckwatch 0.7.0 uses when its field sweep releases a workload's provisioned fields. The SDK's list of reserved codes now matches deckwatch's.

### Documentation

- **Host behaviour now documented for deckwatch v0.7.0** (released 2026-11-25), which reads plugin `events`, deletes `delete_kubernetes_resources` objects, returns the deprovision `message`, fills `trace_context` while exporting OTLP traces, and releases an application's provisioned fields when its last resource goes:
  - README: the sandbox's failed calls and logging channels, the events and tracing section, the type reference, "Host behaviour" (with a v0.6.7 comparison and a new "Status, Kubernetes Events and notifications" section), and "Known host issues" (two new: deckwatch#301 and deckwatch#302; deckwatch#250 is fixed);
  - rustdoc in `src/lib.rs` and `src/telemetry.rs`;
  - CLAUDE.md's type table: every SDK type now matches deckwatch's copy field for field (and, with the fix above, serde attribute for serde attribute).
- Corrected two older claims: `PluginMetadata.name` isn't used for logs or the UI (only the MCP tuning block), and `wants_service_account` results aren't shown in the UI or audit log.
- **Host behaviour re-checked against the v0.7.0 release** (tag on `5c6fdef`). Changes after the first draft, which described deckwatch `main` at `58ff03c`, that affect plugins:
  - more inherited variables are refused: static AWS credentials and the OTLP exporter's headers (deckwatch#298);
  - MCP `validate_plugin` runs plugins with no network access, git token or inherited values (deckwatch#298);
  - masked config values must be re-entered after a plugin's `source` or `sha256` changes, and an upload to an unpinned plugin clears them (deckwatch#342);
  - the field sweep only releases workloads stamped with the database's `plugins.deckwatch.io/fields-owner` id, and every application with a resource is reconciled (deckwatch#345);
  - event text has the query values and fragments of URLs masked too, not only the userinfo (deckwatch#299);
  - MCP `provision_resource` rejects non-string field values instead of dropping every field (deckwatch#302, fixed by deckwatch#298).
- **Corrected:**
  - `PluginResource.singleton`: deckwatch allows only one of each resource per application anyway, and without `singleton` a duplicate fails only after `provision()` ran (deckwatch#336);
  - `output_keys` isn't shown anywhere;
  - `PluginResource.label`, `icon` and `description`: where deckwatch's UI shows them;
  - extism's HTTP handling is the same in v0.6.7 (extism 1.30), and redirects bypass `allowed_hosts` (deckwatch#318).
- New README sections: "Security notes for plugin authors", and plugin upgrades under "Releasing your plugin". Known host issues gain deckwatch#318, #326 and #336.
- `ConfigFieldType::KeyValue`: deckwatch 0.7.0 shows a text input of the JSON, not one row per pair (deckwatch#267). On v0.6.7 and older, the metadata parse failure is logged only at `DEBUG`, `min_deckwatch_version` isn't checked, and the plugin still runs with its stored `config` values.
- README, "The sandbox": a request that extism can't make traps the whole export call, and the plugin can't catch it. That covers a host not in `allowed_hosts`, a bad URL, DNS or connection failures, and a response body over 50 MiB. extism has no HTTP timeout of its own, and deckwatch sets no call time limit, so a server that never answers blocks the call. Also what deckwatch does with each export when that happens. Found while building deckwatch-plugin-example's webhook.

## [0.10.0] - 2026-11-24

0.10.0 catches the SDK up with deckwatch's own copy of these types: sidecar volumes and mounts, split resource requests and limits, init containers, and `min_deckwatch_version`. It also adds structured plugin events and W3C trace context, and a `key_value` config field type. Future additions break plugins less: every struct derives `Default`, and enums are `#[non_exhaustive]`. Upgrading is a mechanical change in plugin code (below). It is wire-compatible with older hosts and plugins, except for `key_value`.

### Breaking (source)

Upgrading from 0.9 needs, at most, these changes in plugin code. All nine live deckwatch plugins needed them, in test code as well as the plugin itself: tests that build inputs (`PluginContext`, the request types) break too. The compiler reports `E0063` (missing fields) for each struct literal, and adding `..Default::default()` fixes it.

- **`match` on `ConfigFieldType` or `ProvisioningStatus` needs a `_` arm.** Both are now `#[non_exhaustive]`, and `ConfigFieldType` gains two variants. In exchange, future variants won't break plugins.
- **Struct literals that name every field** of `PluginMetadata`, `PluginContext`, `PluginResult`, `ResourceProvisionRequest`, `ResourceProvisionResult`, `ResourceDeprovisionRequest`, `ResourceDeprovisionResult` or `SidecarSpec` need the new fields, or switch to `..Default::default()`. Every struct now derives `Default`.
- `ConfigFieldType::Select`'s discriminant changed from 3 to 4 (it only matters if you cast the enum to an integer).

### Breaking (wire)

- **`ConfigFieldType::KeyValue` (`"key_value"`) can't be read by hosts built on SDK 0.9 or earlier, or by deckwatch releases up to v0.6.7.** They reject the whole `PluginMetadata`, so the plugin loses all its config fields and resources. Don't use `key_value` until your deckwatch release supports it (deckwatch `main` since `278de71`). Every other change in this release is wire-compatible in both directions with 0.9.0 and 0.3.0; `tests/wire_compat.rs` checks this.

### Added

- `McpTuningField` and `PluginMetadata.mcp_tuning_fields`: operator-tunable lines of MCP guidance (#12).
- `PluginMetadata.min_deckwatch_version`: minimum deckwatch version; older hosts skip the plugin (#11).
- `ResourceDeprovisionResult.delete_kubernetes_resources` and `KubernetesObjectRef` (with `new`, `service_account` and `job` constructors): let `deprovision()` ask deckwatch to delete a ServiceAccount or Job (#14). No deckwatch version supports this yet; hosts ignore it.
- `ConfigFieldType::KeyValue` and `parse_key_value_field()`: a key/value-pairs config field, stored as a JSON object of strings (#16).
- `ConfigFieldType::Unknown`: any unrecognised `field_type` deserializes to it instead of failing (#16).
- `SidecarSpec`: `cpu_request`, `cpu_limit`, `memory_request`, `memory_limit`, `volumes`, `volume_mounts`, `primary_volume_mounts`; new types `VolumeSpec` and `VolumeMountSpec` (#13).
- `PluginResult.init_containers` and `ResourceProvisionResult.init_containers` (#13).
- `Default` on every public struct; `PartialEq` and `Eq` on `ProvisioningStatus` (#20).
- `PluginEvent` and `EventSeverity` (`info`, `warning`, `error`, plus an `Unknown` catch-all that hosts treat as `warning`): structured events with a stable `code` (`"<plugin-name>.<code>"`), a `message`, and optional `resource_id`, `object`, `retryable` and `hint`. A partial event still parses. New `events` field, omitted when empty, on `PluginResult`, `ResourceProvisionResult` and `ResourceDeprovisionResult` (#25).
- Event helpers `info`, `warn`, `error` and `push_event` on those three results. Each also copies the event (`PluginEvent::legacy_text()`, `"<code>: <message>"`) into `errors`, `warnings` or, on deprovision, `message`, so hosts that don't read `events` still log it. No deckwatch version reads `events` yet (#25).
- `trace_context`, a W3C `traceparent`, on `PluginContext`, `ResourceProvisionRequest` and `ResourceDeprovisionRequest` (omitted when `None`), and `trace_headers()` on each: the `traceparent` header for a plugin's outbound HTTP calls, when the value is valid. No deckwatch version sends it yet (#25).
- `telemetry` module: the span attribute names `deckwatch.plugin.name`, `deckwatch.plugin.version` and `deckwatch.plugin.export`, the `traceparent` header name, and the event codes reserved for the host (`plugin.unspecified`, `plugin.fetch_failed`, `plugin.checksum_mismatch`, `plugin.load_failed`, `plugin.trap`, `plugin.timeout`, `plugin.output_invalid`, `plugin.k8s_apply_failed`, `plugin.policy_rejected`) (#25).

### Changed

- `SidecarSpec.port`, `cpu` and `memory` are omitted from the JSON when `None` (previously `null`). Hosts accept both.
- `SidecarSpec.cpu` and `memory` are deprecated in favour of the split request/limit fields. They still set both values where the split fields are unset.
- `ConfigFieldType` and `ProvisioningStatus` are `#[non_exhaustive]` (#20).
- The minimum supported Rust version is declared: 1.82 (`rust-version`). The wasm32 build has needed it since 0.7.0 (`now()` uses an `unsafe extern` block); it is now stated and tested.

### Fixed

- The crate's own tests compile again (`E0063`, missing `provisioned_resources`).
- Rustdoc claims that deckwatch's code contradicts, about `ProvisioningStatus`, deprovision `message`, `deployment_annotations`/`deployment_labels`, MCP tuning, `required`, `provides`, `depends_on` and `retry_after_secs` (#18).
- The docs no longer say `extism_pdk::log!` can't reach deckwatch's logs. extism 1.x turns it into `tracing` events (target `extism::pdk`), which deckwatch keeps by default since deckwatch#256 (#24).

### Documentation

- README rewritten against the code and deckwatch's host behaviour (#18, #19): every type and field with its JSON contract, the plugin exports and sandbox, verified examples, host behaviour as of deckwatch `fc03ec2`, differences in the deckwatch v0.6.7 release, and known host issues (alexconrey/deckwatch#244–#251).
- README "Events and tracing": reporting events, forwarding the trace, the `telemetry` constants, and the `PluginEvent` and `EventSeverity` type reference (#25).
- README: the `crate-type` advice now says `"rlib"` breaks host tests only when the `#[plugin_fn]` exports aren't limited to wasm32 (#24).

### Build and CI

- CI on every PR and on `main`: fmt, clippy (host and wasm32), tests, wasm32 build, rustdoc, the MSRV job, and `cargo semver-checks` against the last release (#17, #21).
- `rust-toolchain.toml` pins Rust 1.99; `Cargo.lock` is committed and CI builds with `--locked` (#17).
- Tests that keep the README type reference in sync with the types (#18) and check wire compatibility with the 0.9.0 and 0.3.0 releases (#21, extended for events and trace context in #25).
- A release workflow creates the GitHub Release from a `v*` tag, after checking the tag against `Cargo.toml` and this file (#22).
- Dependabot: weekly grouped version updates for cargo and GitHub Actions, with a cooldown; Dependabot alerts and security updates enabled (#23).

## [0.9.0] - 2026-08-14

### Added

- `ProvisioningStatus` (`Pending`, `Available`, `Failed`), with `ResourceProvisionResult.status` and `retry_after_secs` (#10).
- `ResourceProvisionResult.warnings`, `PluginResult.warnings` (#10).
- `PluginResult.deployment_annotations` and `deployment_labels` (#10).
- `WantsServiceAccount` and `PluginResult.wants_service_account` (#10).
- `PluginContext.provisioned_resources` (#10).

## [0.8.2] - 2026-08-13

### Added

- `ResourceProvisionResult.sidecars`, for sidecar-based plugins (#9).

## [0.8.1] - 2026-08-13

### Added

- `ResourceDeprovisionRequest` and `ResourceDeprovisionResult`, for a `deprovision()` export (#8).

## [0.8.0] - 2026-08-12

### Added

- `ResourceProvisionResult.deployment_annotations` (#7).

The `v0.8.0` tag's `Cargo.toml` still says 0.6.0.

## [0.7.0] - 2026-08-12

### Added

- `now()`: the host's clock (`extism:host/user::now`), for wasm32, where `SystemTime::now()` panics (#6).

The `v0.7.0` tag's `Cargo.toml` still says 0.6.0.

## [0.6.0] - 2026-08-12

### Added

- `PluginResource` and `PluginMetadata.resources`: infrastructure a plugin can provision (#5).
- `ResourceProvisionRequest` and `ResourceProvisionResult`, for a `provision()` export (#5).

## [0.5.1] - 2026-08-12

### Added

- `PluginResult.errors`, for errors the host logs (#4). (A new public field is breaking under Rust semver; it shipped in a patch release.)

The `v0.5.1` tag's `Cargo.toml` still says 0.5.0.

## [0.5.0] - 2026-08-12

### Added

- `ConfigField`, `ConfigFieldType` (`String`, `Secret`, `Bool`, `Select`) and `PluginMetadata.config_schema` (#3).

## [0.4.0] - 2026-08-10

### Added

- `PluginMetadata` (name, version, description, `provides`, `depends_on`, `optional_depends_on`), for a `metadata()` export (#2).
- `PluginContext.plugin_outputs` and `PluginResult.outputs`, to pass data between plugins (#2).

## [0.3.0] - 2026-08-10

### Added

- `PluginResult.service_account_name` (#1).

## [0.2.0] - 2026-08-06

### Added

- `EnvVarSpec.value_from` (`EnvVarSource`, `SecretKeyRef`, `ConfigMapKeyRef`) and the `EnvVarSpec::value`, `secret_key_ref` and `config_map_key_ref` constructors.
- `PluginResult.kubernetes_resources`.

## 0.1.0 - untagged

The initial `PluginContext`, `PluginResult`, `EnvVarSpec` and `SidecarSpec`. There is no `v0.1.0` tag; it is part of `v0.2.0`'s history.

[0.10.3]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.10.2...main
[0.10.2]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.10.1...v0.10.2
[0.10.1]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.8.2...v0.9.0
[0.8.2]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/alexconrey/deckwatch-plugin-sdk/releases/tag/v0.2.0
