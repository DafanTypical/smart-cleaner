import { Modal, Pager } from "./components";
import {
  t,
  language,
  chooseLanguage,
  initializeLanguage,
  errorText,
  historyDetail,
} from "./i18n";
import { Vault, type Operation } from "./Vault";
import { Vault as VaultIcon, Languages } from "lucide-react";
import { useEffect, useState, useRef, ReactNode } from "react";
import { createRoot } from "react-dom/client";
import {
  LayoutDashboard,
  ScanLine,
  ChartPie,
  Blocks,
  Brush,
  History as Clock,
  Settings,
  Moon,
  Sun,
  ShieldCheck,
  ArrowRight,
  ChevronRight,
  FolderOpen,
  HardDrive,
  RefreshCw,
  Trash2,
  Files,
  Search,
  LockKeyhole,
  Folder,
  File,
  Ellipsis,
  X,
  ArrowDown,
  ArrowUp,
  ArrowUpRight,
  Check,
  Info,
  ScanSearch,
  Square,
  Layers,
  Monitor,
  FileBox,
  Archive,
  FileText,
  Database,
  PackageOpen,
  CircleCheck,
  LoaderCircle,
  Shield,
  ChevronLeft,
  ChartNoAxesColumn,
  LucideIcon,
} from "lucide-react";
import {
  bytes,
  num,
  date,
  call,
  dictionaries,
  colors,
  Entry,
  Page,
  Drive,
  Summary,
  Selection,
  Program,
  Progress,
  History,
} from "./model";
import logo from "../logo.svg";
import art from "./scan.svg";
import "./style.css";

const types: Record<string, LucideIcon> = {
  temp: FileBox,
  cache: Database,
  logs: FileText,
  installer: PackageOpen,
  remnant: Archive,
  large: Layers,
  dupes: Files,
};
const empty: Page = {
  items: [],
  count: 0,
  crumbs: [],
  selection: { count: 0, size: 0 },
};
const initial: Summary = { count: 0, size: 0, history: [], groups: [] };
const initProgress: Progress = {
  count: 0,
  bytes: 0,
  skipped: 0,
  phase: 0,
  total: 0,
  done: 0,
  cancel: false,
};
const driveName = (d: Drive) =>
  d.name ||
  (
    {
      2: t("removable_drive"),
      3: t("local_disk"),
      4: t("network_drive"),
      5: t("optical_drive"),
      6: t("ram_drive"),
    } as Record<number, string>
  )[d.ty] ||
  t("drive");
function Ring({ d, i }: { d: Drive; i: number }) {
  const used = d.total ? Math.round(100 * (1 - d.free / d.total)) : 0;
  return (
    <div
      className="ring"
      title={d.ready ? t("used") + " " + bytes(d.total - d.free) : t("no_data")}
    >
      <svg viewBox="0 0 100 100">
        <circle cx="50" cy="50" r="43" />
        <circle
          cx="50"
          cy="50"
          r="43"
          stroke={used > 90 ? "#ff9560" : colors[i % 12]}
          strokeDasharray={used * 2.702 + " 271"}
          strokeLinecap="round"
        />
      </svg>
      <strong>{d.ready ? used + "%" : "—"}</strong>
    </div>
  );
}
function Treemap({
  items,
  total,
  open,
}: {
  items: Entry[];
  total: number;
  open: (e: Entry) => void;
}) {
  const cells = items.filter((e) => e.size > 0).slice(0, 12);
  const rest = total - cells.reduce((n, e) => n + e.size, 0);
  if (rest > 0)
    cells.push({ ...cells[0], id: 0, name: t("other"), size: rest });
  function split(
    list: Entry[],
    x: number,
    y: number,
    w: number,
    h: number,
  ): ReactNode {
    if (!list.length) return null;
    const e = list[0];
    if (list.length === 1)
      return (
        <button
          title={e.name + " · " + bytes(e.size)}
          key={e.id}
          disabled={!e.id}
          onClick={() => open(e)}
          style={{
            left: x + "%",
            top: y + "%",
            width: w + "%",
            height: h + "%",
            backgroundColor: e.id ? colors[cells.indexOf(e)] : "#63718f",
          }}
        >
          {w > 5 && h > 10 && (
            <span>
              {e.name}
              {h > 26 && <b>{bytes(e.size)}</b>}
            </span>
          )}
        </button>
      );
    const sum = list.reduce((v, c) => v + c.size, 0);
    let i = 1,
      part = e.size;
    while (i < list.length - 1 && part + list[i].size / 2 < sum / 2) {
      part += list[i++].size;
    }
    const f = part / sum,
      a = list.slice(0, i),
      b = list.slice(i);
    return w * 4 > h ? (
      <>
        {split(a, x, y, w * f, h)}
        {split(b, x + w * f, y, w * (1 - f), h)}
      </>
    ) : (
      <>
        {split(a, x, y, w, h * f)}
        {split(b, x, y + h * f, w, h * (1 - f))}
      </>
    );
  }
  return cells.length ? (
    <div className="map">{split(cells, 0, 0, 100, 100)}</div>
  ) : null;
}
function Timeline({ events }: { events: History[] }) {
  return (
    <section className="panel timeline">
      {!events.length ? (
        <div className="row muted">
          <Clock />
          {t("your_scans_and_cleanups_will_appear_here")}
        </div>
      ) : (
        events.map((e, i) => (
          <div key={i} className="row">
            <span className="tile">
              {e.action === "scan" ? (
                <ScanLine />
              ) : e.action === "clean" ? (
                <Trash2 />
              ) : (
                <Shield />
              )}
            </span>
            <div className="grow">
              <b>
                {e.action === "scan"
                  ? t("scan") + " " + num(e.count) + " " + t("items")
                  : e.action === "clean"
                    ? t("in_windows_recycle_bin")
                    : (
                        {
                          vault: t("smart_vault"),
                          permanent: t("permanently_deleted"),
                          purge: t("removed_from_smart_vault"),
                          restore: t("restored"),
                        } as Record<string, string>
                      )[e.action] || t("skipped")}
              </b>
              <small className="cut" title={e.path}>
                {e.path}
              </small>
              <small>{historyDetail(e.detail)}</small>
            </div>
            <div className="right">
              <b>{bytes(e.size)}</b>
              <small>{date(e.time)}</small>
            </div>
          </div>
        ))
      )}
    </section>
  );
}
function App() {
  const [lang, setLang] = useState(language);
  const { safety, labels, reasons } = dictionaries();
  const [permanent, setPermanent] = useState(false),
    [warn, setWarn] = useState(false),
    [folder, setFolder] = useState<Entry>(),
    [vaultKey, refreshVault] = useState(0);
  const nav: [string, LucideIcon][] = [
    [t("dashboard"), LayoutDashboard],
    [t("smart_scan"), ScanLine],
    [t("disk_analyzer"), ChartPie],
    [t("applications"), Blocks],
    [t("junk_cleaner"), Brush],
    [t("history"), Clock],
    [t("settings"), Settings],
    ["Smart Vault", VaultIcon],
  ];
  const [tab, setTab] = useState(0),
    [theme, setTheme] = useState(localStorage.theme || "dark"),
    [hash, setHash] = useState(localStorage.hash === "yes");
  const [drives, setDrives] = useState<Drive[]>([]),
    [root, setRoot] = useState(""),
    [summary, setSummary] = useState(initial),
    [busy, setBusy] = useState(false),
    [progress, setProgress] = useState(initProgress),
    [loading, setLoading] = useState(false);
  const [page, setPage] = useState(empty),
    [parent, setParent] = useState(1),
    [offset, setOffset] = useState(0),
    [kind, setKind] = useState("junk"),
    [risk, setRisk] = useState(""),
    [search, setSearch] = useState(""),
    [sort, setSort] = useState("size"),
    [asc, setAsc] = useState(false),
    [update, refresh] = useState(0);
  const [detail, inspect] = useState<Entry>(),
    [menu, context] = useState<{ e: Entry; x: number; y: number }>(),
    [preview, setPreview] = useState<number>(),
    [cleaning, setCleaning] = useState(false),
    [result, setResult] = useState<Operation & { permanent: boolean }>(),
    [message, notify] = useState(""),
    [apps, setApps] = useState<Program[]>([]),
    [program, setProgram] = useState<Program>(),
    [appFilter, filterApps] = useState("all"),
    [appBusy, setAppBusy] = useState(false);
  const pane = useRef<HTMLElement>(null);
  const change = () => refresh((v) => v + 1);
  const fail = (err: unknown) => notify(errorText(err));
  const loadDrives = () =>
    call<Drive[]>("drives")
      .then((d) => {
        setDrives(d);
        setRoot((r) => r || d.find((v) => v.ready)?.path || "");
      })
      .catch(fail);
  const reload = () => {
    loadDrives();
    call<Summary>("summary").then(setSummary).catch(fail);
  };
  function go(t: number, category = "junk", id = 1) {
    setSearch("");
    setRisk("");
    setKind(category);
    setTab(t);
    setPermanent(false);
    setParent(id);
    setOffset(0);
    setSort(category === "dupes" ? "hash" : "size");
    setAsc(false);
    context(undefined);
    inspect(undefined);
    pane.current?.scrollTo(0, 0);
  }
  function switchTheme(t: string) {
    localStorage.theme = t;
    setTheme(t);
  }
  function hashes(v: boolean) {
    localStorage.hash = v ? "yes" : "no";
    setHash(v);
  }
  function loadApps(refresh = false) {
    setAppBusy(true);
    (refresh ? call("refresh") : Promise.resolve())
      .then(() => call<Program[]>("apps"))
      .then(setApps)
      .catch(fail)
      .finally(() => setAppBusy(false));
  }
  useEffect(reload, []);
  useEffect(() => {
    if (tab === 3) loadApps();
  }, [tab]);
  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => notify(""), 6500);
    return () => clearTimeout(timer);
  }, [message]);
  useEffect(() => {
    if (!busy) return;
    const t = setInterval(
      () =>
        call<Progress | null>("progress")
          .then((p) => {
            if (p) setProgress(p);
          })
          .catch(fail),
      250,
    );
    return () => clearInterval(t);
  }, [busy]);
  useEffect(() => {
    if ((tab !== 2 && tab !== 4) || !summary.meta) return;
    let alive = true;
    setLoading(true);
    const t = setTimeout(
      () =>
        call<Page>(
          "page",
          preview !== undefined
            ? { preview: true, offset }
            : {
                kind: tab === 4 ? kind : "",
                risk,
                parent,
                offset,
                search,
                sort,
                asc,
              },
        )
          .then((p) => {
            if (alive) setPage(p);
          })
          .catch(fail)
          .finally(() => {
            if (alive) setLoading(false);
          }),
      search ? 280 : 5,
    );
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [
    summary,
    tab,
    kind,
    risk,
    parent,
    offset,
    search,
    sort,
    asc,
    update,
    preview,
  ]);
  async function scan(path = root) {
    if (!path || busy) return;
    go(1);
    setProgress(initProgress);
    setBusy(true);
    try {
      await call("scan", { root: path, hashes: hash });
      setPage(empty);
      reload();
      notify(t("scan_complete"));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  }
  async function pick() {
    try {
      const path = await call<string | null>("pick");
      if (path) {
        setRoot(path);
        go(1);
      }
    } catch (e) {
      fail(e);
    }
  }
  function select(a: object) {
    call<Selection>("select", a)
      .then((s) => {
        setPage((p) => ({ ...p, selection: s }));
        change();
      })
      .catch(fail);
  }
  function confirm() {
    call<{ revision: number }>("preview", { permanent })
      .then((r) => {
        setOffset(0);
        setLoading(true);
        setPreview(r.revision);
      })
      .catch(fail);
  }
  async function clean() {
    setCleaning(true);
    try {
      const outcome = folder
        ? await call<Operation>("folderVault", {
            id: folder.id,
            path: folder.path,
            confirmed: true,
          })
        : await call<Operation>("clean", {
            revision: preview,
            confirmed: true,
            permanent,
            permanentConfirmed: warn,
          });
      setResult({ ...outcome, permanent: !folder && permanent });
      setPermanent(false);
      setPage(empty);
    } catch (e) {
      fail(e);
    } finally {
      setPreview(undefined);
      setWarn(false);
      setFolder(undefined);
      setCleaning(false);
      setOffset(0);
      reload();
      change();
    }
  }
  const open = (e: Entry) => (e.dir ? go(2, "", e.id) : inspect(e));
  const reveal = (e: Entry) => call("show", { id: e.id }).catch(fail);
  const system = (action: string) => call("system", { action }).catch(fail);
  const { meta, groups } = summary;
  const total = groups.reduce((n, g) => n + g.allowed, 0);
  const sel = page.selection;
  const combo = (
    <div className="row controls">
      <select
        aria-label={t("scan_location")}
        value={root}
        disabled={busy}
        onChange={(e) => {
          if (e.target.value === "pick") pick();
          else setRoot(e.target.value);
        }}
      >
        {!root && <option value="">{t("choose_a_drive")}</option>}
        {root && !drives.some((d) => d.path === root) && (
          <option value={root}>{root}</option>
        )}
        {drives
          .filter((d) => d.ready)
          .map((d) => (
            <option key={d.path} value={d.path}>
              {driveName(d)} ({d.path.slice(0, 2)})
            </option>
          ))}
        <option value="pick">{t("choose_a_folder")}</option>
      </select>
      <button
        className="primary"
        disabled={busy || !root}
        onClick={() => scan()}
      >
        <ScanLine />
        {t("start_scan")}
      </button>
    </div>
  );
  const hero = (
    <section className="hero">
      <img src={art} alt="" />
      <div className="heroBody">
        {busy ? (
          <>
            <h2>
              {progress.cancel
                ? t("stopping")
                : [
                    t("scanning_files"),
                    t("calculating_sizes"),
                    t("comparing_hashes"),
                  ][progress.phase]}
            </h2>
            <p>
              {num(progress.count)} {t("items_99")} {bytes(progress.bytes)}{" "}
              {t("skipped_100")} {num(progress.skipped)}
            </p>
            <progress
              {...(progress.total
                ? { max: progress.total, value: progress.done }
                : {})}
            />
            <div className="row">
              <button
                disabled={progress.cancel}
                onClick={() => call("stop").catch(fail)}
              >
                <Square size={14} />
                {t("stop")}
              </button>
              {progress.total > 0 &&
                num(progress.done) + " / " + num(progress.total)}
            </div>
          </>
        ) : (
          <>
            <h2>{t("smart_scan")}</h2>
            <p>
              {t("see_what_takes_up_space_on_your_drive_and")}
              <br /> {t("which_files_you_can_safely_remove")}
            </p>
            {combo}
          </>
        )}
      </div>
    </section>
  );
  const hashOption = (
    <label className="row option">
      <Files />
      <div className="grow">
        <b>{t("find_duplicates")}</b>
        <small>{t("compare_file_contents_with_blake3_the_scan_will_ta")}</small>
      </div>
      <input
        type="checkbox"
        className="toggle"
        disabled={busy}
        checked={hash}
        onChange={(e) => hashes(e.target.checked)}
      />
    </label>
  );
  const searchBox = (
    <label className="search row">
      <Search />
      <input
        placeholder={
          tab === 3 ? t("search_applications") : t("search_by_path_or_name")
        }
        value={search}
        onChange={(e) => {
          setSearch(e.target.value);
          setOffset(0);
        }}
      />
      {search && (
        <button
          className="plain"
          onClick={() => {
            setOffset(0);
            setSearch("");
          }}
        >
          <X />
        </button>
      )}
    </label>
  );
  const trash = drives.filter((d) => d.trash);
  const filtered = apps
    .filter(
      (a) =>
        (appFilter !== "unused" || a.unused) &&
        a.name.toLowerCase().includes(search.toLowerCase()),
    )
    .sort((a, b) =>
      appFilter === "name" ? a.name.localeCompare(b.name) : b.size - a.size,
    );
  function fileRows(review = false) {
    return (
      <section className="panel table">
        {!review && (
          <div className="row headers">
            <span className="grow">{t("name")}</span>
            <span>{t("type")}</span>
            <span>{t("modified")}</span>
            <span>{t("size")}</span>
          </div>
        )}
        {loading ? (
          <div className="center">
            <LoaderCircle className="spin" />
            {t("loading")}
          </div>
        ) : (
          page.items.map((e) => (
            <div
              className="row file"
              key={e.id}
              onContextMenu={(ev) => {
                ev.preventDefault();
                if (!review)
                  context({
                    e,
                    x: Math.min(ev.clientX, innerWidth - 255),
                    y: Math.min(ev.clientY, innerHeight - 180),
                  });
              }}
            >
              {!review && (
                <input
                  type="checkbox"
                  aria-label={t("select") + " " + e.name}
                  checked={e.selected}
                  disabled={!e.eligible || busy}
                  onChange={() => select({ id: e.id, value: !e.selected })}
                />
              )}
              <button
                className="plain grow"
                onClick={() => (review ? inspect(e) : open(e))}
                title={e.path}
              >
                {e.dir ? <Folder className="folder" /> : <File />}
                <div className="grow">
                  <b className="cut">{e.name}</b>
                  {e.hash && (
                    <small className="cut">
                      BLAKE3 · {e.hash.slice(0, 12)} ·{" "}
                      {e.keeper ? t("keep") : t("copy")}
                    </small>
                  )}
                  {(tab === 4 || review || search || risk) && (
                    <small className="cut">{e.path}</small>
                  )}
                </div>
              </button>
              {!review && (
                <>
                  <span className="cut">
                    {e.dir ? t("folder") : e.ext.toUpperCase() || t("file")}
                  </span>
                  <span>{date(e.time, true)}</span>
                </>
              )}
              <span>{bytes(e.size)}</span>
              <i title={safety[e.risk]} className={"dot " + e.risk} />
              <button
                className="icon plain"
                onClick={(ev) =>
                  review
                    ? inspect(e)
                    : context({
                        e,
                        x: Math.min(ev.clientX, innerWidth - 255),
                        y: Math.min(ev.clientY, innerHeight - 180),
                      })
                }
              >
                {review ? <Info /> : <Ellipsis />}
              </button>
            </div>
          ))
        )}
        <Pager count={page.count} offset={offset} set={setOffset} />
      </section>
    );
  }
  return (
    <div
      className={"shell " + theme}
      onClick={() => menu && context(undefined)}
      onContextMenu={(e) => e.preventDefault()}
    >
      <aside>
        <div className="brand row">
          <img src={logo} />
          Smart Cleaner
        </div>
        <nav>
          {[0, 1, 2, 3, 4, 7, 5, 6].map((i) => {
            const [name, Icon] = nav[i];
            return (
              <button
                key={i}
                className={tab === i ? "active" : ""}
                onClick={() => go(i)}
              >
                <Icon />
                {name}
                {busy && i === 1 && <LoaderCircle className="spin" />}
              </button>
            );
          })}
        </nav>
        <div className="grow" />
        <div className="offline row">
          <ShieldCheck />
          <div>
            <b>{t("local_mode")}</b>
            <small>{t("your_data_stays_on_this_pc")}</small>
          </div>
        </div>
      </aside>
      <main ref={pane}>
        <div className="wrap">
          <header className="row">
            <h1>{nav[tab][0]}</h1>
            <div className="grow" />
            {busy && tab !== 1 && (
              <button className="link" onClick={() => go(1)}>
                <LoaderCircle className="spin" />
                {t("scanning")}
              </button>
            )}
            <button
              className="icon"
              title={t("switch_theme")}
              onClick={() => switchTheme(theme === "dark" ? "light" : "dark")}
            >
              {theme === "dark" ? <Sun /> : <Moon />}
            </button>
            <button
              className="icon"
              title={t("refresh_data")}
              disabled={appBusy}
              onClick={() => {
                reload();
                if (tab === 3) loadApps(true);
                refreshVault((v) => v + 1);
                notify(t("refreshing_data"));
              }}
            >
              <RefreshCw className={appBusy ? "spin" : ""} />
            </button>
          </header>
          <article key={tab}>
            {(tab === 0 || tab === 1) && hero}
            {tab === 0 && (
              <>
                <div className="heading row">
                  <h2>{t("drives")}</h2>
                  <small className="badge">{drives.length}</small>
                  <div className="grow" />
                  <button className="link" onClick={pick} disabled={busy}>
                    <FolderOpen />
                    {t("choose_folder")}
                  </button>
                </div>
                <div className="drives">
                  {drives.map((d, i) => (
                    <button
                      key={d.path}
                      className="panel drive"
                      disabled={!d.ready || busy}
                      onClick={() => {
                        setRoot(d.path);
                        go(1);
                      }}
                      title={t("select_for_scanning")}
                    >
                      <Ring d={d} i={i} />
                      <div className="grow">
                        <div className="row">
                          <HardDrive />
                          <b className="cut">
                            {driveName(d)} ({d.path.slice(0, 2)})
                          </b>
                        </div>
                        {d.ready ? (
                          <>
                            <div className="amount">
                              {bytes(d.free)} <small>{t("free")}</small>
                            </div>
                            <small>
                              {bytes(d.total - d.free)} {t("used_of")}{" "}
                              {bytes(d.total)}
                            </small>
                          </>
                        ) : (
                          <small>{t("unavailable_for_local_scanning")}</small>
                        )}
                      </div>
                      <ArrowUpRight />
                    </button>
                  ))}
                </div>
                <div className="heading row">
                  <h2>{t("quick_actions")}</h2>
                </div>
                <div className="actions">
                  {(
                    [
                      [
                        ChartPie,
                        t("disk_map"),
                        meta
                          ? bytes(summary.size) + " " + t("indexed")
                          : t("folder_and_file_sizes"),
                        2,
                      ],
                      [
                        Brush,
                        t("junk_cleaner"),
                        meta
                          ? bytes(total) + " " + t("eligible")
                          : t("cache_and_temporary_files"),
                        4,
                      ],
                      [Blocks, t("applications"), t("size_and_activity"), 3],
                    ] as [LucideIcon, string, string, number][]
                  ).map(([Icon, label, sub, index]) => (
                    <button
                      className="panel quick"
                      onClick={() => go(index)}
                      key={index}
                    >
                      <span className="tile">
                        <Icon />
                      </span>
                      <div className="grow">
                        <b>{label}</b>
                        <small>{sub}</small>
                      </div>
                      <ChevronRight />
                    </button>
                  ))}
                </div>
                <div className="heading row">
                  <h2>{t("recent_activity")}</h2>
                  <span className="grow" />
                  <button className="link" onClick={() => go(5)}>
                    {t("full_history")}
                    <ArrowRight />
                  </button>
                </div>
                <Timeline events={summary.history.slice(0, 3)} />
              </>
            )}
            {tab === 1 && (
              <>
                <h2 className="heading">{t("scan_settings")}</h2>
                <section className="panel">
                  <div className="row option">
                    <FolderOpen />
                    <div className="grow">
                      <b className="cut" title={root}>
                        {root || t("folder_or_drive")}
                      </b>
                      <small>
                        {t(
                          "links_junctions_and_cloud_placeholders_are_skipped",
                        )}
                      </small>
                    </div>
                    <button disabled={busy} onClick={pick}>
                      {t("browse")}
                    </button>
                  </div>
                  {hashOption}
                </section>
                {meta && (
                  <>
                    <h2 className="heading">{t("last_completed_scan")}</h2>
                    <section className="panel pad">
                      <b className="break">
                        {meta.root} · {date(meta.time)}
                      </b>
                      <p>
                        {num(summary.count)} {t("files")} {bytes(summary.size)}{" "}
                        {t("skipped_100")} {num(meta.skipped)} ·{" "}
                        {meta.hashes
                          ? t("with_duplicate_detection")
                          : t("without_duplicate_detection")}
                      </p>
                      <div className="row">
                        <button onClick={() => go(2)}>
                          <ChartPie />
                          {t("disk_map")}
                        </button>
                        <button className="primary" onClick={() => go(4)}>
                          {t("review_cleanup")} {bytes(total)}
                          <ArrowRight />
                        </button>
                      </div>
                    </section>
                  </>
                )}
              </>
            )}
            {(tab === 2 || tab === 4) &&
              (!meta ? (
                <section className="panel center empty">
                  <ScanSearch />
                  <h2>{t("run_your_first_scan")}</h2>
                  <p>{t("choose_a_drive_or_folder_to_analyze")}</p>
                  <button className="primary" onClick={() => go(1)}>
                    {t("smart_scan")} <ArrowRight />
                  </button>
                </section>
              ) : (
                <>
                  <div className="row snapshot">
                    <span className="cut grow" title={meta.root}>
                      {meta.root} · {date(meta.time)} · {num(summary.count)}{" "}
                      {t("files")} {bytes(summary.size)}
                    </span>
                    <button className="link" onClick={() => go(1)}>
                      {t("new_scan")}
                      <ChevronRight />
                    </button>
                  </div>
                  {tab === 4 && (
                    <>
                      <div className="row heading">
                        <h2>
                          {t("eligible_150")} {bytes(total)}
                        </h2>
                        <div className="grow" />
                        <button
                          disabled={busy}
                          onClick={() => select({ kind: "green", value: true })}
                        >
                          <Check />
                          {t("select_low_risk")}
                        </button>
                      </div>
                      <div className="groups">
                        {Object.entries(types).map(([k, Icon]) => {
                          const g = groups.find((v) => v.kind === k);
                          return (
                            <div
                              className={
                                "panel group " + (kind === k ? "chosen" : "")
                              }
                              key={k}
                            >
                              <button
                                className="plain grow"
                                onClick={() => go(4, k)}
                              >
                                <Icon />
                                <div>
                                  <b>{labels[k]}</b>
                                  <small>
                                    {k === "dupes" && !meta.hashes
                                      ? t("detection_disabled")
                                      : num(g?.count || 0) +
                                        " · " +
                                        bytes(g?.size || 0)}
                                  </small>
                                </div>
                              </button>
                              {!!g?.available && (
                                <button
                                  title={
                                    t("select_eligible_files") +
                                    " " +
                                    bytes(g.allowed)
                                  }
                                  className="icon"
                                  disabled={busy}
                                  onClick={() =>
                                    select({ kind: k, value: true })
                                  }
                                >
                                  <Check />
                                </button>
                              )}
                            </div>
                          );
                        })}
                        <button
                          className="panel group"
                          onClick={() => system("bin")}
                        >
                          <Trash2 />
                          <div>
                            <b>{t("windows_recycle_bin")}</b>
                            <small>
                              {trash.length
                                ? num(
                                    trash.reduce(
                                      (s, d) => s + d.trash!.items,
                                      0,
                                    ),
                                  ) +
                                  " · " +
                                  bytes(
                                    trash.reduce(
                                      (s, d) => s + d.trash!.size,
                                      0,
                                    ),
                                  )
                                : t("open_in_explorer")}
                            </small>
                          </div>
                          <ArrowUpRight />
                        </button>
                      </div>
                      <p className="hint">
                        {t(
                          "categories_can_overlap_the_check_mark_selects_elig",
                        )}
                      </p>
                      {kind === "dupes" && (
                        <section className="panel option">
                          {meta.hashes ? (
                            t(
                              "groups_are_initially_sorted_by_hash_one_copy_in_ea",
                            )
                          ) : (
                            <button
                              onClick={() => {
                                hashes(true);
                                go(1);
                              }}
                            >
                              {t("enable_hash_comparison_for_the_next_scan")}
                            </button>
                          )}
                        </section>
                      )}
                    </>
                  )}
                  {tab === 2 && (
                    <>
                      <div className="row crumbs">
                        {page.crumbs.map((c, i) => (
                          <button
                            className="link cut"
                            key={c.id}
                            onClick={() => go(2, "", c.id)}
                            title={c.path}
                          >
                            {i > 0 ? <ChevronRight /> : <HardDrive />}
                            {i === 0 ? c.path : c.path.split("\\").pop()}
                          </button>
                        ))}
                      </div>
                      {!search &&
                        !risk &&
                        !offset &&
                        sort === "size" &&
                        !asc &&
                        !loading && (
                          <Treemap
                            items={page.items}
                            total={page.crumbs.at(-1)?.size || 0}
                            open={open}
                          />
                        )}
                    </>
                  )}
                  <div className="row tools">
                    {searchBox}
                    {tab === 4 && (
                      <select
                        value={kind}
                        onChange={(e) => go(4, e.target.value)}
                      >
                        {["junk", "allowed", ...Object.keys(types)].map((k) => (
                          <option key={k} value={k}>
                            {labels[k]}
                          </option>
                        ))}
                      </select>
                    )}
                    <select
                      value={risk}
                      onChange={(e) => {
                        setRisk(e.target.value);
                        setOffset(0);
                      }}
                    >
                      <option value="">{t("all_risks")}</option>
                      {Object.entries(safety).map(([k, n]) => (
                        <option value={k} key={k}>
                          {n}
                        </option>
                      ))}
                    </select>
                    <select
                      value={sort}
                      onChange={(e) => {
                        setSort(e.target.value);
                        setOffset(0);
                      }}
                    >
                      <option value="size">{t("size")}</option>
                      <option value="type">{t("type")}</option>
                      <option value="time">{t("date")}</option>
                      <option value="name">{t("name")}</option>
                      <option value="hash">{t("hash")}</option>
                    </select>
                    <button
                      className="icon"
                      title={t("sort_direction")}
                      onClick={() => {
                        setAsc(!asc);
                        setOffset(0);
                      }}
                    >
                      {asc ? <ArrowUp /> : <ArrowDown />}
                    </button>
                  </div>
                  {fileRows()}
                  {!!sel.count && (
                    <div className="row panel bar">
                      <b>
                        {num(sel.count)} {t("selected")} {bytes(sel.size)}
                      </b>
                      <div className="grow" />
                      <button
                        disabled={busy}
                        onClick={() => select({ kind: "all", value: false })}
                      >
                        {t("clear_selection")}
                      </button>
                      <select
                        value={permanent ? "permanent" : "safe"}
                        onChange={(e) =>
                          setPermanent(e.target.value === "permanent")
                        }
                        disabled={busy}
                        aria-label={t("deletion_mode")}
                      >
                        <option value="safe">{t("safeMode")}</option>
                        <option value="permanent">
                          {t("permanent_delete")}
                        </option>
                      </select>
                      <button
                        disabled={busy || loading}
                        className="primary"
                        onClick={confirm}
                      >
                        {t("preview")}
                        <ArrowRight />
                      </button>
                    </div>
                  )}
                </>
              ))}
            {tab === 3 && (
              <>
                <div className="row tools">
                  {searchBox}
                  <select
                    value={appFilter}
                    onChange={(e) => filterApps(e.target.value)}
                  >
                    <option value="all">{t("by_size")}</option>
                    <option value="name">{t("by_name")}</option>
                    <option value="unused">{t("inactive_for_90_days")}</option>
                  </select>
                </div>
                <p className="hint">
                  {t("smart_cleaner_records_local_observations_every_30_")}
                </p>
                <section className="panel table">
                  {appBusy ? (
                    <div className="center">
                      <LoaderCircle className="spin" />
                      {t("checking_applications")}
                    </div>
                  ) : !filtered.length ? (
                    <div className="center">{t("no_matches")}</div>
                  ) : (
                    filtered.map((a) => (
                      <div key={a.id} className="row option app">
                        <span className="tile">
                          <Blocks />
                        </span>
                        <div className="grow">
                          <b className="cut" title={a.name}>
                            {a.name}
                          </b>
                          <small>
                            {t("installed")}{" "}
                            {/^[0-9]{8}$/.test(a.date)
                              ? new Date(
                                  +a.date.slice(0, 4),
                                  +a.date.slice(4, 6) - 1,
                                  +a.date.slice(6),
                                ).toLocaleDateString(language)
                              : a.date || t("no_data_175")}
                          </small>
                          {a.unused && (
                            <small className="yellow">
                              {t("check_whether_you_still_need_this_app")}
                            </small>
                          )}
                        </div>
                        <div>
                          <b>
                            {a.size
                              ? (a.measured ? "" : "≈ ") + bytes(a.size)
                              : t("no_data")}
                          </b>
                          <small>
                            {a.measured
                              ? t("scanned")
                              : a.size
                                ? t("registry")
                                : t("size_unknown")}
                          </small>
                        </div>
                        <div>
                          <b>
                            {!a.observed || !a.first
                              ? t("history_unavailable")
                              : a.last
                                ? date(a.last)
                                : t("no_launches_observed")}
                          </b>
                          <small>
                            {a.observed && a.first
                              ? num(a.count) +
                                " " +
                                t("sessions_since") +
                                " " +
                                date(a.first, true)
                              : t("no_observations")}
                          </small>
                        </div>
                        <button onClick={() => setProgram(a)}>
                          {a.msi || a.uninstaller
                            ? t("uninstall")
                            : t("windows")}
                          <ArrowUpRight />
                        </button>
                      </div>
                    ))
                  )}
                </section>
              </>
            )}
            {tab === 7 && (
              <Vault
                refresh={vaultKey}
                busy={busy}
                reload={reload}
                fail={fail}
              />
            )}
            {tab === 5 && (
              <>
                <div className="row tools">
                  {searchBox}
                  <button onClick={() => system("bin")}>
                    <Trash2 />
                    {t("open_recycle_bin")}
                  </button>
                </div>
                <p className="hint">
                  {t("the_latest_250_entries_on_this_device_open_smart_v")}
                </p>
                <Timeline
                  events={summary.history.filter((e) =>
                    (e.path + historyDetail(e.detail))
                      .toLowerCase()
                      .includes(search.toLowerCase()),
                  )}
                />
              </>
            )}
            {tab === 6 && (
              <>
                <section className="panel">
                  <div className="row option">
                    <Languages />
                    <div className="grow">
                      <b>{t("interface_language")}</b>
                    </div>
                    <select
                      aria-label={t("interface_language")}
                      value={lang}
                      onChange={(e) => {
                        chooseLanguage(e.target.value);
                        setLang(language);
                        notify("");
                      }}
                    >
                      <option value="en">English</option>
                      <option value="ru">{t("russian")}</option>
                    </select>
                  </div>
                  <div className="row option">
                    <Monitor />
                    <div className="grow">
                      <b>{t("appearance")}</b>
                    </div>
                    <select
                      value={theme}
                      onChange={(e) => switchTheme(e.target.value)}
                    >
                      <option value="dark">{t("dark")}</option>
                      <option value="light">{t("light")}</option>
                    </select>
                  </div>
                  {hashOption}
                </section>
                <h2 className="heading">{t("safety")}</h2>
                <section className="panel pad">
                  {Object.entries(safety).map(([k, v], i) => (
                    <div className="row legend" key={k}>
                      <i className={"dot " + k} />
                      <b>{v}</b>
                      <span>
                        {
                          [
                            t("verified_location_age_and_format"),
                            t("review_contents_before_cleanup"),
                            t("system_and_personal_data_are_protected"),
                            t("cleanup_is_disabled_until_the_purpose_is_known"),
                          ][i]
                        }
                      </span>
                    </div>
                  ))}
                </section>
                <h2 className="heading">Smart Cleaner · 0.2.0</h2>
                <section className="panel pad">
                  <b>{t("local_data")}</b>
                  <p>
                    {t("the_last_scan_index_history_and_application_statis")}
                  </p>
                  <small>
                    {t("sizes_reflect_logical_file_lengths_skipped_items_c")}
                  </small>
                </section>
              </>
            )}
          </article>
        </div>
      </main>

      {menu && (
        <>
          <div className="dismiss" onContextMenu={() => context(undefined)} />
          <section
            className="panel context"
            style={{ top: menu.y, left: menu.x }}
          >
            <button onClick={() => inspect(menu.e)}>
              <Info />
              {t("details")}
            </button>
            <button onClick={() => reveal(menu.e)}>
              <FolderOpen />
              {t("show_in_explorer")}
            </button>
            {menu.e.kind === "tempFolder" && menu.e.risk === "yellow" && (
              <button disabled={busy} onClick={() => setFolder(menu.e)}>
                <VaultIcon />
                {t("smart_vault")}
              </button>
            )}
            {menu.e.dir ? (
              <button onClick={() => open(menu.e)}>
                <Folder />
                {t("open_on_map")}
              </button>
            ) : (
              <button
                disabled={busy || !menu.e.eligible}
                onClick={() =>
                  select({ id: menu.e.id, value: !menu.e.selected })
                }
              >
                <Check />
                {menu.e.selected
                  ? t("clear_selection")
                  : t("select_for_cleanup")}
              </button>
            )}
          </section>
        </>
      )}
      {folder && (
        <Modal
          title={t("move_folder_to_smart_vault")}
          close={cleaning ? undefined : () => setFolder(undefined)}
        >
          <p className="break">
            {folder.path} · {bytes(folder.size)}
          </p>
          <p>{t("only_temporary_folders_whose_entire_contents_pass_")}</p>
          <div className="row foot">
            <button disabled={cleaning} onClick={() => setFolder(undefined)}>
              {t("cancel")}
            </button>
            <button className="primary" disabled={cleaning} onClick={clean}>
              {t("smart_vault")}
            </button>
          </div>
        </Modal>
      )}
      {preview !== undefined && (
        <Modal
          title={t("review_cleanup_207")}
          close={
            cleaning || warn
              ? undefined
              : () => {
                  setPreview(undefined);
                  setOffset(0);
                }
          }
          wide
        >
          <p>
            {t("selected_208")} {num(sel.count)} · {bytes(sel.size)}.{" "}
            {permanent
              ? t("permanent_deletion_cannot_be_undone")
              : t("files_stay_on_disk_in_smart_vault_space_freed_0_b")}
          </p>
          {cleaning ? (
            <div className="center">
              <LoaderCircle className="spin" />
              {t("checking_and_processing_files")}
            </div>
          ) : (
            <>
              {fileRows(true)}
              <div className="row foot">
                <button
                  onClick={() => {
                    setPreview(undefined);
                    setOffset(0);
                  }}
                >
                  {t("cancel")}
                </button>
                <button
                  className={permanent ? "danger" : "primary"}
                  disabled={
                    loading ||
                    !page.items.length ||
                    page.items.some((e) => !e.selected)
                  }
                  onClick={() => (permanent ? setWarn(true) : clean())}
                >
                  <Trash2 />
                  {permanent ? t("permanent_delete") : t("move_to_smart_vault")}
                </button>
              </div>
            </>
          )}
        </Modal>
      )}
      {warn && !cleaning && (
        <Modal title={t("delete_permanently")} close={() => setWarn(false)}>
          <p>
            {num(sel.count)} · {bytes(sel.size)}
          </p>
          <p>{t("files_will_bypass_smart_vault_and_the_windows_recy")}</p>
          <div className="row foot">
            <button onClick={() => setWarn(false)}>{t("cancel")}</button>
            <button className="danger" onClick={clean}>
              {t("confirm_permanent_deletion")}
            </button>
          </div>
        </Modal>
      )}
      {detail && (
        <Modal title={labels[detail.kind]} close={() => inspect(undefined)}>
          <h3 className="break">{detail.name}</h3>
          <small className="break">{detail.path}</small>
          <div className="row facts">
            <b>{bytes(detail.size)}</b>
            <span className={detail.risk}>{safety[detail.risk]}</span>
            {!detail.eligible && <LockKeyhole size={15} />}
          </div>
          <small>
            {t("modified_216")} {date(detail.time)} {t("accessed")}{" "}
            {date(detail.access)}
          </small>
          <p>
            {t("application")} {detail.app || t("unidentified")}
          </p>
          {reasons[detail.kind]?.map((s, i) => (
            <div className="reason" key={i}>
              <b>
                {
                  [
                    t("purpose"),
                    t("why_it_takes_up_space"),
                    t("impact_of_deletion"),
                  ][i]
                }
              </b>
              <small>{s}</small>
            </div>
          ))}
          {detail.hash && (
            <div className="reason">
              <b>
                {detail.keeper
                  ? t("protected_copy")
                  : t("matching_content_found")}
              </b>
              <small className="break">BLAKE3 · {detail.hash}</small>
            </div>
          )}
          <div className="row foot">
            <button onClick={() => reveal(detail)}>
              <FolderOpen />
              {t("show_in_explorer_225")}
            </button>
            {detail.eligible && preview === undefined && (
              <button
                className="primary"
                disabled={busy}
                onClick={() => {
                  select({ id: detail.id, value: !detail.selected });
                  inspect(undefined);
                }}
              >
                {detail.selected ? t("clear_selection") : t("select")}
              </button>
            )}
          </div>
        </Modal>
      )}
      {program && (
        <Modal
          title={t("uninstall_application")}
          close={() => setProgram(undefined)}
        >
          <h3>{program.name}</h3>
          <p>
            {program.uninstaller
              ? t("launch_the_registered_uninstaller") +
                " " +
                program.uninstaller +
                "?"
              : program.msi
                ? t("windows_installer_will_open_to_remove_this_program")
                : t("find_the_application_in_windows_installed_apps_and")}
          </p>
          <div className="row foot">
            <button onClick={() => setProgram(undefined)}>{t("cancel")}</button>
            <button
              className="primary"
              onClick={() => {
                if (program.msi || program.uninstaller)
                  call("uninstall", {
                    id: program.id,
                    path: program.uninstaller,
                    confirmed: true,
                  }).catch(fail);
                else system("apps");
                setProgram(undefined);
              }}
            >
              {t("continue")}
              <ArrowUpRight />
            </button>
          </div>
        </Modal>
      )}
      {result && (
        <Modal title={t("cleanup_complete")} close={() => setResult(undefined)}>
          <h3>
            {result.permanent ? t("permanently_deleted") : t("smart_vault")} ·{" "}
            {num(result.count)} · {bytes(result.size)}
          </h3>
          <small>{t("spaceNote")}</small>
          <p>
            {t("disk_space_freed")} {bytes(result.freed)}
            {result.delta != null && (
              <>
                <br />
                {t("delta")} {result.delta < 0 ? "−" : "+"}
                {bytes(Math.abs(result.delta))}
              </>
            )}
            <br />
            {t("skipped_233")} {result.failed}
          </p>
          {result.errors.map((err) => (
            <small key={err} className="break">
              {errorText(err)}
            </small>
          ))}
          <div className="row foot">
            {!result.permanent && (
              <button
                onClick={() => {
                  setResult(undefined);
                  go(7);
                }}
              >
                Smart Vault
              </button>
            )}
            <button className="primary" onClick={() => setResult(undefined)}>
              {t("done")}
            </button>
          </div>
        </Modal>
      )}
      {message && (
        <button className="toast" onClick={() => notify("")}>
          {message}
          <X />
        </button>
      )}
    </div>
  );
}
initializeLanguage().then(() =>
  createRoot(document.getElementById("root")!).render(<App />),
);
