import React, { FormEvent, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  ArrowDownToLine,
  Check,
  Download,
  FileSearch,
  PackageCheck,
  RefreshCw,
  Search,
  Send,
  Settings,
  SlidersHorizontal,
  UploadCloud
} from "lucide-react";
import "./styles.css";

type PackageStatus = "draft" | "published";

type Package = {
  id: string;
  name: string;
  description: string;
  type: "skill" | "mcp-server";
  category: string;
  tags: string[];
  scope: "user" | "project" | "both";
  compatibility: string;
  version: string;
  content: string;
  status: PackageStatus;
  published_at?: string | null;
};

type PackageVersion = {
  package_id: string;
  version: string;
  package: Package;
  published_at: string;
};

type RegistryStatus = {
  initialized: boolean;
  data_dir: string;
  package_count: number;
  sync_manifest_exists: boolean;
  managed_file_count: number;
  unmanaged_conflict_count: number;
};

type SettingsResponse = {
  export_targets: {
    codex?: string | null;
    claude?: string | null;
  };
};

type TargetSuggestion = {
  target: "codex" | "claude";
  path: string;
  exists: boolean;
};

type TargetDiscovery = {
  suggestions: TargetSuggestion[];
};

type ProjectReport = {
  exists: boolean;
  project_root: string;
  config_path: string;
  packages: { id: string; version: string; scope?: string | null }[];
  overrides: { id: string; replaces: string }[];
  missing_pins: { id: string; version: string }[];
  unpublished_pins: { id: string; version: string }[];
  version_mismatches: {
    id: string;
    declared_version: string;
    registry_version: string;
  }[];
  conflicts: { id: string; reason: string }[];
};

type Notice = {
  kind: "ok" | "error";
  text: string;
};

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    headers: init?.body ? { "content-type": "application/json" } : undefined,
    ...init
  });
  const body = await response.text();
  const data = body ? JSON.parse(body) : null;
  if (!response.ok) {
    throw new Error(data?.error ?? `${response.status} ${response.statusText}`);
  }
  return data as T;
}

function App() {
  const [status, setStatus] = useState<RegistryStatus | null>(null);
  const [settings, setSettings] = useState<SettingsResponse>({
    export_targets: {}
  });
  const [targetSuggestions, setTargetSuggestions] = useState<TargetSuggestion[]>([]);
  const [packages, setPackages] = useState<Package[]>([]);
  const [versions, setVersions] = useState<PackageVersion[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Package[]>([]);
  const [source, setSource] = useState("");
  const [codex, setCodex] = useState("");
  const [claude, setClaude] = useState("");
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [lastReport, setLastReport] = useState<unknown>(null);
  const [projectReport, setProjectReport] = useState<ProjectReport | null>(null);
  const [categoryFilter, setCategoryFilter] = useState<string>("");
  const [tagFilter, setTagFilter] = useState<string>("");
  const [statusFilter, setStatusFilter] = useState<string>("");
  const [nameFilter, setNameFilter] = useState<string>("");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());

  const selected = useMemo(() => {
    const found = packages.find((pkg) => pkg.id === selectedId);
    return found ?? packages[0];
  }, [packages, selectedId]);

  const anyFilterActive =
    categoryFilter !== "" ||
    tagFilter !== "" ||
    statusFilter !== "" ||
    nameFilter.trim() !== "";

  const uniqueCategories = useMemo(
    () => [...new Set(packages.map((p) => p.category))].sort(),
    [packages]
  );

  const uniqueTags = useMemo(
    () => [...new Set(packages.flatMap((p) => p.tags))].sort(),
    [packages]
  );

  const filteredPackages = useMemo(() => {
    let list = packages;
    if (categoryFilter) {
      list = list.filter((p) => p.category === categoryFilter);
    }
    if (tagFilter) {
      list = list.filter((p) => p.tags.includes(tagFilter));
    }
    if (statusFilter) {
      list = list.filter((p) => p.status === statusFilter);
    }
    const nameQuery = nameFilter.trim().toLowerCase();
    if (nameQuery) {
      list = list.filter(
        (p) =>
          p.name.toLowerCase().includes(nameQuery) ||
          p.id.toLowerCase().includes(nameQuery)
      );
    }
    return list;
  }, [packages, categoryFilter, tagFilter, statusFilter, nameFilter]);

  async function refresh(showNotice = false) {
    const [nextStatus, nextSettings, nextPackages] = await Promise.all([
      api<RegistryStatus>("/api/status"),
      api<SettingsResponse>("/api/settings"),
      api<Package[]>("/api/packages")
    ]);
    setStatus(nextStatus);
    setSettings(nextSettings);
    setCodex(nextSettings.export_targets.codex ?? "");
    setClaude(nextSettings.export_targets.claude ?? "");
    setPackages(nextPackages);
    if (!selectedId && nextPackages.length > 0) {
      setSelectedId(nextPackages[0].id);
    }
    if (showNotice) {
      setNotice({ kind: "ok", text: "Registry data refreshed." });
    }
  }

  useEffect(() => {
    refresh().catch((error) =>
      setNotice({ kind: "error", text: error.message })
    );
    api<TargetDiscovery>("/api/settings/discover-targets")
      .then((discovery) => setTargetSuggestions(discovery.suggestions))
      .catch(() => setTargetSuggestions([]));
    api<ProjectReport>("/api/project")
      .then(setProjectReport)
      .catch(() => setProjectReport(null));
  }, []);

  useEffect(() => {
    if (!selected?.id) {
      setVersions([]);
      return;
    }
    api<PackageVersion[]>(`/api/packages/${selected.id}/versions`)
      .then(setVersions)
      .catch(() => setVersions([]));
  }, [selected?.id, selected?.status]);

  async function runAction<T>(label: string, action: () => Promise<any>) {
    setBusy(true);
    setNotice(null);
    try {
      const report = await action();
      setLastReport(report);
      await refresh();
      setNotice({
        kind: "ok",
        text: (report as any)?.noticeLabel ?? label
      });
    } catch (error) {
      setNotice({
        kind: "error",
        text: error instanceof Error ? error.message : String(error)
      });
    } finally {
      setBusy(false);
    }
  }

  async function batchPublish() {
    if (selectedIds.size === 0) return;
    setBusy(true);
    setNotice(null);
    const ids = [...selectedIds];
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        await api(`/api/packages/${id}/publish`, { method: "POST" });
        ok++;
      } catch (e) {
        errors.push(`${id}: ${e instanceof Error ? e.message : String(e)}`);
      }
    }
    setSelectedIds(new Set());
    await refresh();
    setNotice({
      kind: errors.length === 0 ? "ok" : "error",
      text:
        errors.length === 0
          ? `${ok} published.`
          : `${ok} published, ${errors.length} errors: ${errors.join("; ")}`
    });
    setBusy(false);
  }

  async function batchMarkDraft() {
    if (selectedIds.size === 0) return;
    setBusy(true);
    setNotice(null);
    const ids = [...selectedIds];
    let ok = 0;
    const errors: string[] = [];
    for (const id of ids) {
      try {
        await api(`/api/packages/${id}/mark-draft`, { method: "POST" });
        ok++;
      } catch (e) {
        errors.push(`${id}: ${e instanceof Error ? e.message : String(e)}`);
      }
    }
    setSelectedIds(new Set());
    await refresh();
    setNotice({
      kind: errors.length === 0 ? "ok" : "error",
      text:
        errors.length === 0
          ? `${ok} marked draft.`
          : `${ok} marked draft, ${errors.length} errors: ${errors.join("; ")}`
    });
    setBusy(false);
  }

  function toggleSelect(id: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  async function installPackage(event: FormEvent) {
    event.preventDefault();
    await runAction("Package installed as a draft.", async () => {
      const report = await api<{
        package?: Package;
        packages?: Package[];
        skipped?: { id: string; reason: string }[];
      }>("/api/install", {
        method: "POST",
        body: JSON.stringify({ source })
      });
      setSource("");
      // Batch import result.
      if (report.packages && report.packages.length > 0) {
        setSelectedId(report.packages[0].id);
        const skipped = report.skipped?.length ? ` (${report.skipped.length} skipped)` : "";
        return {
          ...report,
          noticeLabel: `Imported ${report.packages.length} package(s)${skipped}.`
        };
      }
      // Single-package install.
      if (report.package) {
        setSelectedId(report.package.id);
      }
      return report;
    });
  }

  async function saveSettings(event: FormEvent) {
    event.preventDefault();
    await runAction("Export targets saved.", () =>
      api<SettingsResponse>("/api/settings", {
        method: "PUT",
        body: JSON.stringify({
          export_targets: {
            codex: codex.trim() || null,
            claude: claude.trim() || null
          }
        })
      })
    );
  }

  async function searchPackages(event: FormEvent) {
    event.preventDefault();
    if (!query.trim()) {
      setResults([]);
      return;
    }
    await runAction("Search complete.", async () => {
      const found = await api<Package[]>(
        `/api/search?q=${encodeURIComponent(query)}`
      );
      setResults(found);
      return found;
    });
  }

  const draftCount = packages.filter((pkg) => pkg.status === "draft").length;
  const publishedCount = packages.filter(
    (pkg) => pkg.status === "published"
  ).length;

  return (
    <main>
      <header className="topbar">
        <div>
          <h1>Skill Registry</h1>
          <p>{status?.data_dir ?? "Loading registry status..."}</p>
        </div>
        <button className="iconButton" onClick={() => refresh(true)} disabled={busy}>
          <RefreshCw size={17} />
          Refresh
        </button>
      </header>

      {notice && <div className={`notice ${notice.kind}`}>{notice.text}</div>}

      <section className="metrics">
        <Metric label="Initialized" value={status?.initialized ? "Yes" : "No"} />
        <Metric label="Packages" value={String(status?.package_count ?? 0)} />
        <Metric label="Published" value={String(publishedCount)} />
        <Metric label="Drafts" value={String(draftCount)} />
      </section>

      <section className="metrics syncMetrics">
        <Metric label="Sync Manifest" value={status?.sync_manifest_exists ? "Yes" : "No"} />
        <Metric label="Managed Files" value={String(status?.managed_file_count ?? 0)} />
        <Metric
          label="Unmanaged/Conflicts"
          value={String(status?.unmanaged_conflict_count ?? 0)}
        />
      </section>

      {(uniqueCategories.length > 0 || uniqueTags.length > 0) && (
        <section className="filters">
          <div className="filterGroup">
            <span className="filterLabel">Status</span>
            <div className="filterChips">
              <button
                className={`chip ${statusFilter === "" ? "chipActive" : ""}`}
                onClick={() => setStatusFilter("")}
              >
                All
              </button>
              <button
                className={`chip ${statusFilter === "draft" ? "chipActive" : ""}`}
                onClick={() => setStatusFilter("draft")}
              >
                Draft
              </button>
              <button
                className={`chip ${statusFilter === "published" ? "chipActive" : ""}`}
                onClick={() => setStatusFilter("published")}
              >
                Published
              </button>
            </div>
          </div>
          <div className="filterGroup">
            <span className="filterLabel">Name</span>
            <input
              className="filterInput"
              value={nameFilter}
              onChange={(e) => setNameFilter(e.target.value)}
              placeholder="Filter by name or id"
            />
          </div>
          <div className="filterGroup">
            <span className="filterLabel">Category</span>
            <div className="filterChips">
              <button
                className={`chip ${categoryFilter === "" ? "chipActive" : ""}`}
                onClick={() => setCategoryFilter("")}
              >
                All
              </button>
              {uniqueCategories.map((cat) => (
                <button
                  key={cat}
                  className={`chip ${categoryFilter === cat ? "chipActive" : ""}`}
                  onClick={() => setCategoryFilter(cat)}
                >
                  {cat}
                </button>
              ))}
            </div>
          </div>
          <div className="filterGroup">
            <span className="filterLabel">Tag</span>
            <div className="filterChips">
              <button
                className={`chip ${tagFilter === "" ? "chipActive" : ""}`}
                onClick={() => setTagFilter("")}
              >
                All
              </button>
              {uniqueTags.map((tag) => (
                <button
                  key={tag}
                  className={`chip ${tagFilter === tag ? "chipActive" : ""}`}
                  onClick={() => setTagFilter(tag)}
                >
                  {tag}
                </button>
              ))}
            </div>
          </div>
        </section>
      )}

      <section className="layout">
        <div className="panel listPanel">
          <div className="panelHeader">
            <h2>Packages</h2>
            <span>{filteredPackages.length}{anyFilterActive ? ` / ${packages.length}` : ""}</span>
          </div>
          {selectedIds.size > 0 && (
            <div className="batchBar">
              <span>{selectedIds.size} selected</span>
              <button onClick={batchPublish} disabled={busy}>
                <PackageCheck size={15} />
                Publish Selected
              </button>
              <button onClick={batchMarkDraft} disabled={busy} className="neutralButton">
                <ArrowDownToLine size={15} />
                Mark Draft Selected
              </button>
              <button onClick={() => setSelectedIds(new Set())} disabled={busy} className="chipButton">
                Clear
              </button>
            </div>
          )}
          <div className="packageList">
            {filteredPackages.length === 0 ? (
              <p className="empty">
                {packages.length === 0
                  ? "No packages in the registry."
                  : "No packages match the current filters."}
              </p>
            ) : (
              filteredPackages.map((pkg) => (
                <div
                  key={pkg.id}
                  className={`packageRowWrap ${pkg.id === selected?.id ? "active" : ""}`}
                >
                  <input
                    type="checkbox"
                    className="packageCheck"
                    checked={selectedIds.has(pkg.id)}
                    onChange={() => toggleSelect(pkg.id)}
                    onClick={(e) => e.stopPropagation()}
                  />
                  <button
                    className="packageRow"
                    onClick={() => setSelectedId(pkg.id)}
                  >
                    <span>
                      <strong>{pkg.name}</strong>
                      <small>{pkg.id}</small>
                    </span>
                    <StatusBadge status={pkg.status} />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>

        <div className="panel detailPanel">
          <div className="panelHeader">
            <h2>Details</h2>
            {selected && <StatusBadge status={selected.status} />}
          </div>
          {selected ? (
            <>
              <div className="detailGrid">
                <Field label="Name" value={selected.name} />
                <Field label="Version" value={selected.version} />
                <Field label="Type" value={selected.type} />
                <Field label="Scope" value={selected.scope} />
                <Field label="Category" value={selected.category} />
                <Field label="Compatibility" value={selected.compatibility || "Any"} />
              </div>
              <p className="description">{selected.description || "No description."}</p>
              <div className="tags">
                {selected.tags.map((tag) => (
                  <span key={tag}>{tag}</span>
                ))}
              </div>
              <pre>{selected.content}</pre>
              <div className="actions">
                <button
                  disabled={busy || selected.status === "published"}
                  onClick={() =>
                    runAction("Package published.", () =>
                      api<Package>(`/api/packages/${selected.id}/publish`, {
                        method: "POST"
                      })
                    )
                  }
                >
                  <PackageCheck size={17} />
                  Publish
                </button>
              </div>
              <div className="versions">
                <h3>Published Versions</h3>
                {versions.length === 0 ? (
                  <p className="empty">No published snapshots yet.</p>
                ) : (
                  versions.map((snapshot) => (
                    <button
                      key={snapshot.version}
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        runAction(`Rolled back to ${snapshot.version}.`, () =>
                          api<Package>(`/api/packages/${selected.id}/rollback`, {
                            method: "POST",
                            body: JSON.stringify({ version: snapshot.version })
                          })
                        )
                      }
                    >
                      <span>{snapshot.version}</span>
                      <small>{snapshot.published_at}</small>
                    </button>
                  ))
                )}
              </div>
            </>
          ) : (
            <p className="empty">Select a package to inspect it.</p>
          )}
        </div>
      </section>

      <section className="tools">
        <form className="panel" onSubmit={installPackage}>
          <h2><Download size={18} /> Install</h2>
          <label>
            Source
            <input
              value={source}
              onChange={(event) => setSource(event.target.value)}
              placeholder="/path/to/package or GitHub URL"
            />
          </label>
          <button disabled={busy || !source.trim()}>
            <Send size={17} />
            Install Draft
          </button>
        </form>

        <form className="panel" onSubmit={searchPackages}>
          <h2><Search size={18} /> Search</h2>
          <label>
            Query
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Find published packages"
            />
          </label>
          <button disabled={busy || !query.trim()}>
            <FileSearch size={17} />
            Search
          </button>
          <div className="resultList">
            {results.map((pkg) => (
              <button key={pkg.id} onClick={() => setSelectedId(pkg.id)} type="button">
                {pkg.name}
              </button>
            ))}
          </div>
        </form>

        <form className="panel settingsPanel" onSubmit={saveSettings}>
          <h2><Settings size={18} /> Export Targets</h2>
          <label>
            Codex
            <input value={codex} onChange={(event) => setCodex(event.target.value)} />
          </label>
          <label>
            Claude
            <input value={claude} onChange={(event) => setClaude(event.target.value)} />
          </label>
          <button disabled={busy}>
            <Check size={17} />
            Save Targets
          </button>
          <div className="suggestions">
            {targetSuggestions.map((suggestion) => (
              <button
                key={`${suggestion.target}:${suggestion.path}`}
                type="button"
                onClick={() =>
                  suggestion.target === "codex"
                    ? setCodex(suggestion.path)
                    : setClaude(suggestion.path)
                }
              >
                Use {suggestion.target} {suggestion.exists ? "found" : "suggested"}
              </button>
            ))}
          </div>
        </form>

        <div className="panel">
          <h2><UploadCloud size={18} /> Sync</h2>
          <p className="muted">Export published skills and adopt existing local skill files.</p>
          <div className="stackedActions">
            <button
              disabled={busy}
              onClick={() =>
                runAction("Sync complete.", () =>
                  api<unknown>("/api/sync", { method: "POST" })
                )
              }
            >
              <UploadCloud size={17} />
              Sync
            </button>
            <button
              disabled={busy}
              onClick={() =>
                runAction("Adoption complete.", () =>
                  api<unknown>("/api/adopt", { method: "POST" })
                )
              }
            >
              <Download size={17} />
              Adopt
            </button>
          </div>
        </div>
      </section>

      <section className="panel projectPanel">
        <div className="panelHeader">
          <h2><SlidersHorizontal size={18} /> Project Declaration</h2>
          <span>{projectReport?.exists ? "configured" : "not configured"}</span>
        </div>
        {projectReport ? (
          <div className="projectGrid">
            <Field label="Project Root" value={projectReport.project_root} />
            <Field label="Config" value={projectReport.config_path} />
            <Field label="Pins" value={String(projectReport.packages.length)} />
            <Field label="Overrides" value={String(projectReport.overrides.length)} />
            <Field label="Missing Pins" value={String(projectReport.missing_pins.length)} />
            <Field label="Conflicts" value={String(projectReport.conflicts.length)} />
          </div>
        ) : (
          <p className="empty">Project declaration status is unavailable.</p>
        )}
        {projectReport &&
        (projectReport.missing_pins.length > 0 ||
          projectReport.unpublished_pins.length > 0 ||
          projectReport.version_mismatches.length > 0 ||
          projectReport.conflicts.length > 0) ? (
          <pre>{JSON.stringify({
            missing_pins: projectReport.missing_pins,
            unpublished_pins: projectReport.unpublished_pins,
            version_mismatches: projectReport.version_mismatches,
            conflicts: projectReport.conflicts
          }, null, 2)}</pre>
        ) : null}
      </section>

      {lastReport ? (
        <section className="panel report">
          <h2>Last Result</h2>
          <pre>{JSON.stringify(lastReport, null, 2)}</pre>
        </section>
      ) : null}
    </main>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function Field({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function StatusBadge({ status }: { status: PackageStatus }) {
  return <em className={`badge ${status}`}>{status}</em>;
}

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
