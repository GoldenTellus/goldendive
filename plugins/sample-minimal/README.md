# Sample Minimal Plugin

Reference goldendive 1.0 plugin package (original, MIT). It demonstrates the
manifest format and action discovery; it performs no OS input, file writes or
network access. The host executes actions through its own `PluginExecutor`
binding — this package itself contains no executable code.

- Source: original goldendive sample (not copied from Skypro/OpenSkydive/StarDive)
- API version: 1
- Permissions: none (no app focus, no file writes, no network)
- Actions: `sample.echo`, `sample.note`

Load it through `gd-plugin::loader::load_manifest_dir` or
`PluginRegistry::load_from_dir`; tests in `gd-plugin` and `gd-discovery` load this
package from the repository. The CLI plugin command is not implemented yet.
