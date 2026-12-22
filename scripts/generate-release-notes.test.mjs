import assert from "node:assert/strict";
import test from "node:test";
import {
  boldPrefix,
  changelogText,
  classifySubject,
  formatCommitHash,
  parseGitLog,
  renderReleaseNotes,
  stampChangelog,
} from "./generate-release-notes.mjs";

test("classifySubject maps conventional types", () => {
  assert.equal(classifySubject("feat(cleaner): add scan").type, "feat");
  assert.equal(classifySubject("fix(deep-cleaner): skip junctions").type, "fix");
  assert.equal(classifySubject("docs(agents): note recycle").type, "docs");
  assert.equal(classifySubject("style(ui): align list").type, "style");
  assert.equal(classifySubject("WIP junk").type, "other");
  assert.equal(classifySubject("feat!: break the api").breaking, true);
});

test("parseGitLog reads hash + subject", () => {
  const commits = parseGitLog("abc1234\tfix(ui): jitter\n");
  assert.deepEqual(commits, [{ hash: "abc1234", subject: "fix(ui): jitter" }]);
});

test("boldPrefix marks type and scope only", () => {
  assert.equal(boldPrefix("feat(care): show results"), "**feat(care):** show results");
  assert.equal(boldPrefix("fix!: drop old file"), "**fix!:** drop old file");
  assert.equal(boldPrefix("random note: with colon"), "random note: with colon");
});

const CHANGELOG = "# Changelog\n\n## Unreleased\n\nNew text.\n\n### Fixed\n\n- One\n\n## 3.0.0\n\nOld text.\n";

test("changelogText prefers the version and falls back to Unreleased", () => {
  assert.equal(changelogText(CHANGELOG, "3.0.0"), "Old text.");
  assert.equal(changelogText(CHANGELOG.replaceAll("\n", "\r\n"), "3.0.1"), "New text.\n\n### Fixed\n\n- One");
  assert.equal(changelogText("# Changelog\n\n## Unreleased\n\n## 3.0.0\n\nOld text.\n", "3.0.1"), "");
});

test("stampChangelog names the unreleased text once", () => {
  const stamped = stampChangelog(CHANGELOG, "3.0.1");
  assert.match(stamped, /## Unreleased\n\n## 3\.0\.1\n\nNew text\./);
  assert.equal(changelogText(stamped, "3.0.1"), changelogText(CHANGELOG, "3.0.1"));
  assert.equal(changelogText(stamped, "3.0.2"), "");
  assert.equal(stampChangelog(stamped, "3.0.1"), stamped);
  assert.equal(stampChangelog(stamped, "3.0.2"), stamped);
});

test("renderReleaseNotes puts the text first and folds the commits", () => {
  const md = renderReleaseNotes({
    version: "3.0.1",
    tag: "v3.0.1",
    bump: "patch",
    fromVersion: "3.0.0",
    previousTag: "v3.0.0",
    repo: "SSujitX/pc-toolkit-pro",
    commits: [{ hash: "aaa1111", subject: "feat(memory): live stats" }],
    summary: "Live memory numbers.",
  });
  assert.ok(md.startsWith("Live memory numbers.\n"));
  assert.doesNotMatch(md, /patch release/);
  const order = ["Live memory", "### Download", "<details>", "All 1 commit<", "### Features", "**feat(memory):** live stats", "</details>", "**Full changelog:**"];
  const places = order.map((text) => md.indexOf(text));
  assert.ok(places.every((place, index) => place >= 0 && (index === 0 || place > places[index - 1])), String(places));
  // GitHub only renders the list inside <details> after an empty line.
  assert.match(md, /<\/summary>\n\n###/);
});

test("renderReleaseNotes groups and lists downloads", () => {
  const md = renderReleaseNotes({
    version: "3.0.1",
    tag: "v3.0.1",
    bump: "patch",
    fromVersion: "3.0.0",
    previousTag: "v3.0.0",
    repo: "SSujitX/pc-toolkit-pro",
    commits: [
      { hash: "aaa1111", subject: "feat(memory): live stats" },
      { hash: "bbb2222", subject: "fix(cleaner): honest recycle size" },
      { hash: "ccc3333", subject: "random note" },
    ],
  });
  assert.ok(md.startsWith("patch release (`3.0.0` → `3.0.1`)."));
  assert.match(md, /### Features/);
  assert.match(md, /### Fixes/);
  assert.match(md, /### Other/);
  assert.match(md, /releases\/download\/v3\.0\.1\/PC\.Toolkit\.Pro\.v3\.0\.1\.Setup\.exe\)/);
  assert.match(md, /releases\/download\/v3\.0\.1\/PC\.Toolkit\.Pro\.v3\.0\.1\.exe\)/);
  assert.match(md, /compare\/v3\.0\.0\.\.\.v3\.0\.1/);
  assert.match(
    md,
    /\[aaa1111\]\(https:\/\/github.com\/SSujitX\/pc-toolkit-pro\/commit\/aaa1111\)/
  );
  assert.doesNotMatch(md, /`aaa1111`/);
});

test("formatCommitHash links to the GitHub commit", () => {
  assert.equal(
    formatCommitHash("ce98a58", "SSujitX/pc-toolkit-pro"),
    "[ce98a58](https://github.com/SSujitX/pc-toolkit-pro/commit/ce98a58)"
  );
  assert.equal(formatCommitHash("ce98a58", ""), "ce98a58");
});
