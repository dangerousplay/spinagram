# slides-layout spike (M0)

Measurement code for `.specs/features/slides/`; results in `.specs/research/slides-spike-results.md`. Own `[workspace]`:
it is not a member of `rust/Cargo.toml` and is never packaged in wheels. Run every build through the repo's memory cap
(`capped -m 6G -- cargo ... -j 4`), see the results file for the exact commands.

`fonts/NotoSans-*.ttf` are Noto Sans (SIL Open Font License 1.1, https://openfontlicense.org), used so every engine shapes
the same glyphs. The slides under `slides/` are synthetic ("Example Co").
