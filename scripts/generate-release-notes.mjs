#!/usr/bin/env node
/**
 * GitHub Release notes: the short text for this version from CHANGELOG.md, the downloads, and all
 * commits since the previous release folded below.
 *
 *   node ./scripts/generate-release-notes.mjs \
 *     --previous-tag v3.0.0 \
 *     --tag v3.0.1 \
 *     --bump patch \
 *     --from-version 3.0.0 \
 *     --version 3.0.1
 *
 * With `--stamp-changelog --version 3.0.1` it only gives the "Unreleased" text in CHANGELOG.md
 * that version number.
 */
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const TYPE_ORDER = [
  "feat",
  "fix",
  "perf",
  "style",
  "refactor",
  "docs",
  "test",
  "build",
  "ci",
  "chore",
  "revert",
  "other",
];

const TYPE_HEADINGS = {
  feat: "Features",
  fix: "Fixes",
  perf: "Performance",
  style: "Design",
  refactor: "Refactors",
  docs: "Docs",
  test: "Tests",
  build: "Build",
  ci: "CI",
  chore: "Chores",
  revert: "Reverts",
  other: "Other",
};

const CHANGELOG = path.resolve(import.meta.dirname, "..", "CHANGELOG.md");
const UNRELEASED = "Unreleased";

const SUBJECT_RE =
  /^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?(!)?:\s+/i;

export function formatCommitHash(hash, repo) {
  const sha = String(hash ?? "").trim();
  if (!sha) return "";
  const repoSlug = String(repo ?? "").trim();
  if (!repoSlug) return sha;
  return `[${sha}](https://github.com/${repoSlug}/commit/${sha})`;
}

export function classifySubject(subject) {
  const text = String(subject ?? "").trim();
  const match = SUBJECT_RE.exec(text);
  if (!match) {
    return { type: "other", breaking: false, subject: text };
  }
  return {
    type: match[1].toLowerCase(),
    breaking: match[3] === "!",
    subject: text,
  };
}

/** "feat(care): show results" → "**feat(care):** show results" */
export function boldPrefix(subject) {
  const prefix = SUBJECT_RE.exec(subject)?.[0];
  return prefix ? `**${prefix.trim()}** ${subject.slice(prefix.length)}` : subject;
}

/** The text below `## <name>`, up to the next `## ` heading. */
function sectionText(changelog, name) {
  const lines = String(changelog ?? "").split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === `## ${name}`);
  if (start === -1) return "";
  const end = lines.findIndex((line, index) => index > start && line.startsWith("## "));
  return lines.slice(start + 1, end === -1 ? undefined : end).join("\n").trim();
}

/** What people should know about this version; empty when nobody wrote it down. */
export function changelogText(changelog, version) {
  return sectionText(changelog, version) || sectionText(changelog, UNRELEASED);
}

/** Turns the "Unreleased" text into the text of `version` and leaves an empty "Unreleased". */
export function stampChangelog(changelog, version) {
  if (sectionText(changelog, version) || !sectionText(changelog, UNRELEASED)) return changelog;
  const heading = new RegExp(`^## ${UNRELEASED}[ \\t]*$`, "m");
  return changelog.replace(heading, `## ${UNRELEASED}\n\n## ${version}`);
}

/** GitHub stores release files with dots in place of spaces. */
function downloadLines({ version, tag, repo }) {
  const link = (label, file) =>
    repo
      ? `**[${label}](https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${file.replaceAll(" ", ".")})**`
      : `**${label}** (\`${file}\`)`;
  return [
    "### Download",
    "",
    `- ${link("Setup", `PC Toolkit Pro v${version} Setup.exe`)}: installs for your account, no administrator rights needed`,
    `- ${link("Portable", `PC Toolkit Pro v${version}.exe`)}: one file that runs without installing`,
    "",
  ];
}

/** The page already shows the product and version as its title, so the notes start with the text. */
export function renderReleaseNotes({ version, tag, bump, fromVersion, previousTag, repo, commits, summary }) {
  const grouped = new Map(TYPE_ORDER.map((type) => [type, []]));
  const breaking = [];

  for (const commit of commits) {
    const classified = classifySubject(commit.subject);
    const line = `- ${boldPrefix(classified.subject)} (${formatCommitHash(commit.hash, repo)})`;
    grouped.get(classified.type)?.push(line);
    if (classified.breaking) breaking.push(line);
  }

  const lines = [];
  if (summary) {
    lines.push(summary, "");
  } else if (bump && fromVersion && fromVersion !== version) {
    lines.push(`${bump} release (\`${fromVersion}\` → \`${version}\`).`, "");
  } else {
    lines.push(`Release of version \`${version}\`.`, "");
  }

  if (breaking.length) {
    lines.push("### Breaking changes", "", ...breaking, "");
  }

  lines.push(...downloadLines({ version, tag, repo }));

  const total = commits.length;
  if (total) {
    lines.push("<details>", `<summary><b>All ${total} ${total === 1 ? "commit" : "commits"}</b></summary>`, "");
  } else {
    lines.push("_No commits in this range._", "");
  }

  for (const type of TYPE_ORDER) {
    const items = grouped.get(type) ?? [];
    if (!items.length) continue;
    lines.push(`### ${TYPE_HEADINGS[type]}`, "", ...items, "");
  }

  if (total) lines.push("</details>", "");

  if (repo) {
    const compare = previousTag
      ? `https://github.com/${repo}/compare/${encodeURIComponent(previousTag)}...${encodeURIComponent(tag)}`
      : `https://github.com/${repo}/releases/tag/${encodeURIComponent(tag)}`;
    lines.push(`**Full changelog:** ${compare}`, "");
  }

  return lines.join("\n");
}

export function parseGitLog(raw) {
  const commits = [];
  for (const line of String(raw).split(/\r?\n/)) {
    if (!line.trim()) continue;
    const tab = line.indexOf("\t");
    if (tab === -1) continue;
    commits.push({
      hash: line.slice(0, tab).trim(),
      subject: line.slice(tab + 1).trim(),
    });
  }
  return commits;
}

function arg(name) {
  const flag = `--${name}`;
  const index = process.argv.indexOf(flag);
  if (index === -1) return "";
  const value = process.argv[index + 1] ?? "";
  if (!value || value.startsWith("--")) return "";
  return value;
}

function git(...args) {
  return execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
}

/** Up to the tag when it exists, so the notes of an older release can be written again. */
function gitLog(previousTag, tag) {
  let end = "HEAD";
  try {
    end = git("rev-parse", "--verify", `refs/tags/${tag}^{commit}`);
  } catch {
    // Not tagged yet.
  }
  return git("log", "--no-merges", "--format=%h%x09%s", previousTag ? `${previousTag}..${end}` : end);
}

function previousTagFallback() {
  try {
    return git("describe", "--tags", "--abbrev=0");
  } catch {
    return "";
  }
}

function main() {
  const version = arg("version");
  const tag = arg("tag") || (version ? `v${version}` : "");
  const bump = arg("bump") || "current";
  const fromVersion = arg("from-version");
  const previousTag = process.argv.includes("--previous-tag")
    ? arg("previous-tag")
    : previousTagFallback();
  const repo = process.env.GITHUB_REPOSITORY || "SSujitX/pc-toolkit-pro";

  if (!version) {
    throw new Error("Missing --version");
  }

  const changelog = readFileSync(CHANGELOG, "utf8");
  if (process.argv.includes("--stamp-changelog")) {
    writeFileSync(CHANGELOG, stampChangelog(changelog, version));
    return;
  }

  const summary = changelogText(changelog, version);
  if (!summary) {
    console.error(`::warning::CHANGELOG.md says nothing about ${version}; the notes only list commits.`);
  }
  const commits = parseGitLog(gitLog(previousTag, tag));
  const notes = renderReleaseNotes({
    version,
    tag,
    bump,
    fromVersion,
    previousTag,
    repo,
    commits,
    summary,
  });
  process.stdout.write(notes);
}

const isMain = (() => {
  try {
    return (
      path.resolve(fileURLToPath(import.meta.url)) === path.resolve(process.argv[1] ?? "")
    );
  } catch {
    return false;
  }
})();

if (isMain) {
  try {
    main();
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exit(1);
  }
}
