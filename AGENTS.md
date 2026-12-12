# For agents and developers

1. To know **how the system is today**, read `docs/system/`. It is the only place guaranteed to be verified.
2. To know **what we intend to build**, read `docs/plans/`. It is not the present.
3. If you change behavior, update `docs/system/` in the same change and note how you verified it.
4. Do not commit directly to `main`.

## Language convention

- **Everything that is code is in English**: identifiers, files, folders, routes, database tables and
  columns, error codes, environment variables, API fields. No exceptions, no Spanish file names.
- **Comments, documentation prose and commit messages are in Spanish.**
- **User-facing text is never hard-coded**: it lives in the i18n catalogs (`es-MX` and `en`).
- Conventional Commits (`feat:`, `fix:`, …).

Full rules: `docs/README.md`.
