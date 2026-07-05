import React, { FormEvent, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  ArrowDownToLine,
  Check,
  Download,
  LogOut,
  PackageCheck,
  RefreshCw,
  Search,
  Settings,
  SlidersHorizontal,
  UploadCloud
} from "lucide-react";
import "./styles.css";

type PackageStatus = "draft" | "published";

type Upstream = {
  source: string;
  kind: string;
  commit?: string | null;
  path?: string | null;
  imported_at: string;
};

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
  upstream?: Upstream | null;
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

type RegistryMode = "local" | "cloud";

type Notice = {
  kind: "ok" | "error";
  text: string;
};

const CLOUD_TOKEN_STORAGE_KEY = "skillmgr.cloudToken";

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const token = localStorage.getItem(CLOUD_TOKEN_STORAGE_KEY)?.trim();
  const headers = new Headers(init?.headers);
  if (init?.body && !headers.has("content-type")) {
    headers.set("content-type", "application/json");
  }
  if (token && !headers.has("authorization")) {
    headers.set("authorization", `Bearer ${token}`);
  }

  const response = await fetch(path, {
    ...init,
    headers
  });
  const body = await response.text();
  const data = body ? JSON.parse(body) : null;
  if (!response.ok) {
    throw new Error(data?.error ?? `${response.status} ${response.statusText}`);
  }
  return data as T;
}

// ---------- static label mappings for Chinese summary & category/source ----------

const TYPE_LABEL: Record<string, string> = {
  skill: "技能",
  "mcp-server": "MCP服务",
};

const SCOPE_LABEL: Record<string, string> = {
  user: "个人",
  project: "项目",
  both: "通用",
};

const CATEGORY_LABEL: Record<string, string> = {
  coding: "编程",
  imported: "导入",
  adopted: "采纳",
  development: "开发",
  utility: "工具",
  testing: "测试",
  deployment: "部署",
  documentation: "文档",
  security: "安全",
  data: "数据",
};

const UPSTREAM_KIND_LABEL: Record<string, string> = {
  github: "GitHub",
  git: "Git",
  local: "本地",
};

function generateChineseSummary(pkg: Package): string {
  const typeLabel = TYPE_LABEL[pkg.type] ?? pkg.type;
  const scopeLabel = SCOPE_LABEL[pkg.scope] ?? pkg.scope;
  const rawDesc = pkg.description?.trim();
  if (!rawDesc) {
    return `${scopeLabel}${typeLabel}，暂无描述`;
  }
  const firstSentence = rawDesc.split(/[.。!!！?？]/)[0].trim();
  const shortDesc =
    firstSentence.length > 80
      ? firstSentence.slice(0, 77) + "..."
      : firstSentence;
  return `${scopeLabel}${typeLabel} — ${shortDesc}`;
}

function getCategoryOrSource(pkg: Package): string {
  if (pkg.upstream) {
    const kindLabel = UPSTREAM_KIND_LABEL[pkg.upstream.kind] ?? pkg.upstream.kind;
    const source = pkg.upstream.path ?? pkg.upstream.source;
    const shortSource = source.replace(/^https?:\/\/github\.com\//, "");
    return `${kindLabel}: ${shortSource}`;
  }
  if (pkg.tags.includes("imported")) {
    return `导入 (${pkg.compatibility || "未知来源"})`;
  }
  return CATEGORY_LABEL[pkg.category] ?? pkg.category;
}

// ---------- WorkbenchActionBar ----------

function WorkbenchActionBar({
  source, onSourceChange, onInstall,
  query, onQueryChange, onSearch, results, onSelectResult,
  codex, claude, onCodexChange, onClaudeChange, onSaveExports, targetSuggestions,
  selectedIds, onBatchPublish, onBatchMarkDraft, onClearSelection,
  onSync, onAdopt,
  busy,
  mode,
}: {
  source: string;
  onSourceChange: (v: string) => void;
  onInstall: (e: FormEvent) => void;
  query: string;
  onQueryChange: (v: string) => void;
  onSearch: (e: FormEvent) => void;
  results: Package[];
  onSelectResult: (id: string) => void;
  codex: string;
  claude: string;
  onCodexChange: (v: string) => void;
  onClaudeChange: (v: string) => void;
  onSaveExports: (e: FormEvent) => void;
  targetSuggestions: TargetSuggestion[];
  selectedIds: Set<string>;
  onBatchPublish: () => void;
  onBatchMarkDraft: () => void;
  onClearSelection: () => void;
  onSync: () => void;
  onAdopt: () => void;
  busy: boolean;
  mode: RegistryMode;
}) {
  const [showExports, setShowExports] = useState(false);

  return (
    <section className="actionBar">
      <div className="actionBarRow">
        <form onSubmit={onInstall}>
          <input
            value={source}
            onChange={(e) => onSourceChange(e.target.value)}
            placeholder="Path or GitHub URL"
          />
          <button disabled={busy || !source.trim()}>
            <Download size={15} />
            Install
          </button>
        </form>

        <form onSubmit={onSearch}>
          <input
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder="Search published packages"
          />
          <button disabled={busy || !query.trim()}>
            <Search size={15} />
            Search
          </button>
        </form>

        {selectedIds.size > 0 && (
          <>
            <span className="batchBadge">{selectedIds.size} selected</span>
            <button onClick={onBatchPublish} disabled={busy}>
              <PackageCheck size={15} />
              Publish Selected
            </button>
            <button onClick={onBatchMarkDraft} disabled={busy} className="neutralButton">
              <ArrowDownToLine size={15} />
              Mark Draft
            </button>
            <button onClick={onClearSelection} disabled={busy} className="chipButton">
              Clear
            </button>
          </>
        )}

        {mode === "local" ? (
          <>
            <button onClick={onSync} disabled={busy}>
              <UploadCloud size={15} />
              Sync
            </button>
            <button onClick={onAdopt} disabled={busy}>
              <Download size={15} />
              Adopt
            </button>
            <button
              onClick={() => setShowExports(!showExports)}
              disabled={busy}
              className={showExports ? "iconButton" : "chipButton"}
            >
              <Settings size={15} />
              Export Targets
            </button>
          </>
        ) : (
          <span className="cloudHint">
            Local export: <code>skillmgr cloud pull</code>
          </span>
        )}
      </div>

      {mode === "local" && showExports && (
        <div className="exportPanel">
          <form onSubmit={onSaveExports}>
            <label>Codex
              <input value={codex} onChange={(e) => onCodexChange(e.target.value)} />
            </label>
            <label>Claude
              <input value={claude} onChange={(e) => onClaudeChange(e.target.value)} />
            </label>
            <button disabled={busy}>
              <Check size={15} />
              Save
            </button>
          </form>
          {targetSuggestions.length > 0 && (
            <div className="suggestions">
              {targetSuggestions.map((s) => (
                <button
                  key={`${s.target}:${s.path}`}
                  type="button"
                  onClick={() =>
                    s.target === "codex"
                      ? onCodexChange(s.path)
                      : onClaudeChange(s.path)
                  }
                >
                  Use {s.target} {s.exists ? "found" : "suggested"}
                </button>
              ))}
            </div>
          )}
        </div>
      )}

      {results.length > 0 && (
        <div className="searchResults">
          {results.map((pkg) => (
            <button key={pkg.id} onClick={() => onSelectResult(pkg.id)} type="button">
              {pkg.name}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

// ---------- App ----------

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
  const [mode, setMode] = useState<RegistryMode | null>(null);
  const [authToken, setAuthToken] = useState(
    () => localStorage.getItem(CLOUD_TOKEN_STORAGE_KEY)?.trim() ?? ""
  );
  const [loginToken, setLoginToken] = useState(authToken);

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

  async function refresh(showNotice = false, modeOverride?: RegistryMode) {
    const activeMode = modeOverride ?? mode ?? "local";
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

    if (activeMode === "local") {
      api<TargetDiscovery>("/api/settings/discover-targets")
        .then((discovery) => setTargetSuggestions(discovery.suggestions))
        .catch(() => setTargetSuggestions([]));
      api<ProjectReport>("/api/project")
        .then(setProjectReport)
        .catch(() => setProjectReport(null));
    } else {
      setTargetSuggestions([]);
      setProjectReport(null);
    }
  }

  useEffect(() => {
    api<{ mode: RegistryMode }>("/api/mode")
      .then((m) => {
        setMode(m.mode);
        if (m.mode === "local" || authToken) {
          refresh(false, m.mode).catch((error) =>
            setNotice({ kind: "error", text: error.message })
          );
        }
      })
      .catch(() => setMode("local"));
  }, []);

  useEffect(() => {
    if (!selected?.id || (mode === "cloud" && !authToken)) {
      setVersions([]);
      return;
    }
    api<PackageVersion[]>(`/api/packages/${selected.id}/versions`)
      .then(setVersions)
      .catch(() => setVersions([]));
  }, [selected?.id, selected?.status, mode, authToken]);

  async function login(event: FormEvent) {
    event.preventDefault();
    const trimmed = loginToken.trim();
    if (!trimmed) return;
    localStorage.setItem(CLOUD_TOKEN_STORAGE_KEY, trimmed);
    setAuthToken(trimmed);
    setNotice(null);
    try {
      await refresh(false, "cloud");
      setNotice({ kind: "ok", text: "Logged in." });
    } catch (error) {
      localStorage.removeItem(CLOUD_TOKEN_STORAGE_KEY);
      setAuthToken("");
      setNotice({
        kind: "error",
        text: error instanceof Error ? error.message : String(error)
      });
    }
  }

  function logout() {
    localStorage.removeItem(CLOUD_TOKEN_STORAGE_KEY);
    setAuthToken("");
    setLoginToken("");
    setStatus(null);
    setPackages([]);
    setVersions([]);
    setSelectedId("");
    setSelectedIds(new Set());
    setNotice({ kind: "ok", text: "Logged out." });
  }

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
    try {
      await refresh();
      setNotice({
        kind: errors.length === 0 ? "ok" : "error",
        text:
          errors.length === 0
            ? `${ok} published.`
            : ok === 0
              ? `Publish failed: ${errors.join("; ")}`
              : `${ok} published, ${errors.length} errors: ${errors.join("; ")}`
      });
    } catch (refreshError) {
      const msg = refreshError instanceof Error ? refreshError.message : String(refreshError);
      setNotice({
        kind: "error",
        text:
          ok === 0
            ? `Publish failed: ${errors.join("; ")}; refresh also failed: ${msg}`
            : errors.length > 0
              ? `${ok} published, ${errors.length} errors: ${errors.join("; ")}; refresh failed: ${msg}`
              : `${ok} published but refresh failed: ${msg}`
      });
    } finally {
      setBusy(false);
    }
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
    try {
      await refresh();
      setNotice({
        kind: errors.length === 0 ? "ok" : "error",
        text:
          errors.length === 0
            ? `${ok} marked draft.`
            : ok === 0
              ? `Mark draft failed: ${errors.join("; ")}`
              : `${ok} marked draft, ${errors.length} errors: ${errors.join("; ")}`
      });
    } catch (refreshError) {
      const msg = refreshError instanceof Error ? refreshError.message : String(refreshError);
      setNotice({
        kind: "error",
        text:
          ok === 0
            ? `Mark draft failed: ${errors.join("; ")}; refresh also failed: ${msg}`
            : errors.length > 0
              ? `${ok} marked draft, ${errors.length} errors: ${errors.join("; ")}; refresh failed: ${msg}`
              : `${ok} marked draft but refresh failed: ${msg}`
      });
    } finally {
      setBusy(false);
    }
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

  if (mode === null) {
    return (
      <main className="loginShell">
        <section className="loginPanel">
          <h1>Skill Registry</h1>
          <p>Loading...</p>
        </section>
      </main>
    );
  }

  if (mode === "cloud" && !authToken) {
    return (
      <CloudLogin
        token={loginToken}
        onTokenChange={setLoginToken}
        onSubmit={login}
        notice={notice}
      />
    );
  }

  return (
    <main tabIndex={-1}>
      <header className="topbar">
        <div>
          <h1>Skill Registry</h1>
          <p>{status?.data_dir ?? "Loading registry status..."}</p>
        </div>
        <div className="topbarActions">
          <button className="iconButton" onClick={() => refresh(true)} disabled={busy}>
            <RefreshCw size={17} />
            Refresh
          </button>
          {mode === "cloud" && (
            <button className="neutralButton" onClick={logout} disabled={busy}>
              <LogOut size={17} />
              Logout
            </button>
          )}
        </div>
      </header>

      {notice && <div className={`notice ${notice.kind}`} role="alert">{notice.text}</div>}

      <section className="metrics">
        <Metric label="Initialized" value={status?.initialized ? "Yes" : "No"} />
        <Metric label="Packages" value={String(status?.package_count ?? 0)} />
        <Metric label="Published" value={String(publishedCount)} />
        <Metric label="Drafts" value={String(draftCount)} />
        <Metric label="Sync" value={status?.sync_manifest_exists ? "Yes" : "No"} />
        <Metric label="Managed" value={String(status?.managed_file_count ?? 0)} />
        <Metric label="Conflicts" value={String(status?.unmanaged_conflict_count ?? 0)} />
      </section>

      <WorkbenchActionBar
        source={source}
        onSourceChange={setSource}
        onInstall={installPackage}
        query={query}
        onQueryChange={setQuery}
        onSearch={searchPackages}
        results={results}
        onSelectResult={setSelectedId}
        codex={codex}
        claude={claude}
        onCodexChange={setCodex}
        onClaudeChange={setClaude}
        onSaveExports={saveSettings}
        targetSuggestions={targetSuggestions}
        selectedIds={selectedIds}
        onBatchPublish={batchPublish}
        onBatchMarkDraft={batchMarkDraft}
        onClearSelection={() => setSelectedIds(new Set())}
        onSync={() => runAction("Sync complete.", () => api<unknown>("/api/sync", { method: "POST" }))}
        onAdopt={() => runAction("Adoption complete.", () => api<unknown>("/api/adopt", { method: "POST" }))}
        busy={busy}
        mode={mode}
      />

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
          <div className="tableWrap">
            {filteredPackages.length === 0 ? (
              <p className="empty">
                {packages.length === 0
                  ? "No packages in the registry."
                  : "No packages match the current filters."}
              </p>
            ) : (
              <table className="skillTable">
                <thead>
                  <tr>
                    <th className="colCheck"></th>
                    <th className="colNameId">名称 / ID</th>
                    <th className="colSummary">摘要</th>
                    <th className="colStatus">状态</th>
                    <th className="colSource">分类 / 来源</th>
                    <th className="colVersion">版本</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredPackages.map((pkg) => (
                    <tr
                      key={pkg.id}
                      className={pkg.id === selected?.id ? "rowActive" : ""}
                      onClick={() => setSelectedId(pkg.id)}
                    >
                      <td className="colCheck">
                        <input
                          type="checkbox"
                          className="packageCheck"
                          checked={selectedIds.has(pkg.id)}
                          onChange={() => toggleSelect(pkg.id)}
                          onClick={(e) => e.stopPropagation()}
                        />
                      </td>
                      <td className="colNameId">
                        <strong>{pkg.name || pkg.id}</strong>
                        <small>({pkg.id})</small>
                      </td>
                      <td className="colSummary" title={generateChineseSummary(pkg)}>
                        {generateChineseSummary(pkg)}
                      </td>
                      <td className="colStatus">
                        <StatusBadge status={pkg.status} />
                      </td>
                      <td className="colSource">
                        {getCategoryOrSource(pkg)}
                      </td>
                      <td className="colVersion">{pkg.version}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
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
              <div className="detailBody">
                <pre>{selected.content}</pre>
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
              </div>
            </>
          ) : (
            <p className="empty">Select a package to inspect it.</p>
          )}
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
    <span className="metricItem">
      <span className="metricLabel">{label}</span>
      <strong>{value}</strong>
    </span>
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

function CloudLogin({
  token,
  onTokenChange,
  onSubmit,
  notice
}: {
  token: string;
  onTokenChange: (value: string) => void;
  onSubmit: (event: FormEvent) => void;
  notice: Notice | null;
}) {
  return (
    <main className="loginShell">
      <section className="loginPanel">
        <h1>Skill Registry</h1>
        <p>Enter the cloud token to continue.</p>
        <form onSubmit={onSubmit}>
          <input
            autoFocus
            type="password"
            value={token}
            onChange={(event) => onTokenChange(event.target.value)}
            placeholder="SKILLMGR_TOKEN"
          />
          <button disabled={!token.trim()}>
            <Check size={17} />
            Login
          </button>
        </form>
        {notice && <div className={`notice ${notice.kind}`} role="alert">{notice.text}</div>}
      </section>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
