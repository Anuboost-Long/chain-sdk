# {{name}} — Agent Memory

{{name}} consumes the Chain SDK (`@chain/sdk`) from the sibling `chain-sdk`
repo. It must never import Tauri, Rust, or any native/OS API directly —
only `@chain/sdk`. See that repo's `AGENTS.md` and `docs/ARCHITECTURE.md`
for the rules this app has to follow, and
`agent-docs/capabilities/<name>/CONTRACT.md` for what each capability
actually does.

## Current state

This is the scaffold produced by `chain init`:

- Tauri + React + TypeScript (via `create-tauri-app`) — a real native
  runtime, not just a browser page. `npm run dev`/`npm run build` run
  `chain dev`/`chain build`, which wrap the real `tauri dev`/`tauri build`
  behind condensed output — this was deliberately changed from
  `create-tauri-app`'s default, where those names only ran Vite. Use
  `npm run dev:web`/`npm run build:web` for frontend-only iteration; keep
  those two script names — the native project's `beforeDevCommand`/
  `beforeBuildCommand` run them.
- The Tauri native project (Rust/Cargo side) lives at `.chain/native/`,
  not the usual `src-tauri/`, and is **generated**, like Next.js's
  `.next`: `chain dev`, `chain build` and `chain update` write it from
  chain-sdk's templates plus this app's `package.json`, every time. A
  deleted, stale or broken `.chain/native` comes back on the next run;
  edits there are overwritten. Native settings live in `package.json`
  `"chain"` (`window`, `permissions`, `readOnlyFolders`, `updates`,
  `capabilities`, ...),
  and the app's identity in `"chain.app"`: `name` and `identifier` —
  **never change `identifier`**, it decides where users' data is. The
  version is `package.json`'s own. Only `.chain/native/Cargo.lock` is
  committed (it pins crate versions); git ignores the rest. `chain
  dev`/`chain build` point Tauri at it via `TAURI_APP_PATH`, so running
  `tauri dev`/`tauri build` directly won't find it.
- `chain build` puts only what ships in `release/<os>-<arch>/` (e.g.
  `release/macos-arm64/`): the app and its installers (`.app` + `.dmg` on
  macOS), that folder replaced on every build. `--target macos-all`
  fills `macos-universal`, `macos-arm64` and `macos-x64` in one go. The
  update feed, with `chain.updates` set, goes to `release-updates/`. Its
  build cache is `.cached/`; `"chain": { "cache": false }` in
  `package.json` deletes that after each build. Both are git-ignored.
- Tailwind CSS v4, wired through `@tailwindcss/vite` in `vite.config.ts`.
  `src/App.css` defines the `chain-navy`/`chain-lime`/`chain-cream` theme
  tokens (matched to `asset/app-icon.svg`) via a Tailwind `@theme` block —
  use them as plain classes (`bg-chain-navy`, `text-chain-lime`, ...),
  don't reach for arbitrary-value brackets or a different palette without
  a reason. Add custom CSS there only when a utility class genuinely
  can't express it.
- Routing via `react-router-dom`'s data router — standard structure:
  - `src/router.tsx` — `createBrowserRouter` route tree. Add new
    top-level pages here as siblings; nest under a parent route only when
    pages genuinely share layout beyond `RootLayout`.
  - `src/layouts/RootLayout.tsx` — shared chrome (`NavBar` + `<Outlet/>`).
  - `src/components/` — pieces shared across routes (currently `NavBar`).
  - `src/pages/` — one component per route (`Home.tsx`, `About.tsx`).
  - `src/App.tsx` just renders `<RouterProvider router={router} />`;
    `src/main.tsx` is untouched from `create-tauri-app`'s default.
    This is standard in-window SPA routing, not Tauri's multi-window API —
    multiple native windows are a different pattern (separate OS-level
    windows, not in-page navigation) and would be a deliberate later choice
    if this app ever needs genuinely separate windows, not a default.
- `src/pages/Home.tsx` calls `desktop.platform.getInfo()` to prove the
  app can reach the Chain SDK end to end.
- Chain's placeholder branding: `asset/app-icon.svg` (used in the nav
  bar) and `asset/icons/` (the full desktop icon set), which the
  generated native project copies for Tauri's bundler.

## Feature development workflow

When implementing application features:

1. Start from the application's roadmap or requirement.
2. Create or update `docs/features/<feature>.md` before substantial implementation.
3. Record the feature's intended behaviour, relevant source locations,
   dependencies and acceptance criteria.
4. Use only `@chain/sdk` for native/platform functionality.
5. If a required Chain capability does not exist:
   - create `docs/chain-sdk-requests/<request>.md`;
   - describe what the application needs, not how Chain should implement it;
   - hand the request to the Chain SDK maintainers;
   - do not bypass Chain with Tauri, Rust or OS APIs.
6. After Chain provides the capability, complete the application feature.
7. Update the feature document with what actually shipped and which Chain
   capability/request it depends on.

## Staying in sync with chain-sdk

Run `chain update` from this app's root any time chain-sdk's templates
change. It does a real three-way merge (like git), not a reset — files
you haven't touched pick up the new template silently; files you've
edited merge cleanly if the changes don't overlap, or get real `<<<<<<< /
======= / >>>>>>>` conflict markers if they do (resolve those before
`npm install` or building). `.chain/baseline/` is the merge ancestor this
depends on — **commit it to git, don't delete or gitignore it**. It
covers the app-side files only; `.chain/native` is regenerated, never
merged.

## Replacing the icon

1. Replace `asset/app-icon.svg` with your own square SVG.
2. Regenerate the desktop set: `npx tauri icon asset/app-icon.svg --output asset/icons`
   (run from this app's root, after installing the Tauri CLI).
3. The next `chain dev`/`chain build` copies them into the native project.

## Next steps

- [ ] Replace `Home`/`About` with real screens — this scaffold's pages
      are placeholders, not a design to keep.
- [ ] Do not add capabilities here speculatively. A capability only gets
      built in `chain-sdk` when this app has a real requirement for it
      (see `chain-sdk/AGENTS.md` rule 7).
- [ ] If this app ever needs genuinely separate OS windows (not just
      in-page routes), that's a Tauri multi-window decision to make
      deliberately — don't reach for it by default.
