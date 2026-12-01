---
name: vault-opt-in
description: Opt a Deployment in to the vault plugin, which adds VAULT_ADDR to its first container. Use when an application needs Vault's address, or a Deployment is missing VAULT_ADDR.
---

# Opt a Deployment in to Vault

The vault plugin adds `VAULT_ADDR` to the first container of each Deployment
whose `metadata.annotations` has `myorg.io/vault: "enabled"`. It ignores the
pod template's annotations.

To opt a Deployment in, add that annotation to its `metadata.annotations`. To
check one, look for the annotation, then for `VAULT_ADDR` in its first
container.
