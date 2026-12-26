import { useEffect, useState } from "react";
import {
  ArchiveRestore,
  ArrowDown,
  ArrowUp,
  Clock,
  File,
  Folder,
  LoaderCircle,
  Search,
  Trash2,
  Vault as VaultIcon,
  X,
} from "lucide-react";
import { call, bytes, date, num } from "./model";
import { Modal, Pager } from "./components";
import { t, errorText } from "./i18n";
type Item = {
  id: number;
  name: string;
  path: string;
  drive: string;
  dir: boolean;
  size: number;
  allocated: number;
  time: number;
  modified: number;
  ready: boolean;
};
export type Operation = {
  count: number;
  size: number;
  freed: number;
  delta?: number | null;
  failed: number;
  errors: string[];
  restored?: string[];
};
type Pending = {
  kind: "purge" | "restore" | "retention";
  items: Item[];
  days?: number;
};
export function Vault({
  refresh,
  busy,
  reload,
  fail,
}: {
  refresh: number;
  busy: boolean;
  reload: () => void;
  fail: (e: unknown) => void;
}) {
  const [items, show] = useState<Item[]>([]),
    [days, period] = useState(0),
    [loading, wait] = useState(true),
    [working, lock] = useState(false);
  const [offset, page] = useState(0),
    [drive, setDrive] = useState(""),
    [filter, setFilter] = useState(""),
    [search, find] = useState(""),
    [sort, order] = useState("time"),
    [asc, toggle] = useState(false);
  const [selected, select] = useState(new Set<number>()),
    [pending, ask] = useState<Pending>(),
    [result, finish] = useState<Operation>();
  async function read() {
    try {
      const data = await call<{ items: Item[]; days: number }>("vault");
      show(data.items);
      if (!data.items.some((e) => e.drive === drive)) setDrive("");
      period(data.days);
      select(new Set());
      page(0);
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    if (!busy) {
      void read();
    }
  }, [refresh, busy]);
  useEffect(() => {
    page(0);
    select(new Set());
  }, [search, filter, drive]);
  const visible = items
    .filter(
      (e) =>
        (!drive || drive === e.drive) &&
        (!filter || filter === (e.dir ? "folders" : "files")) &&
        e.path.toLowerCase().includes(search.toLowerCase()),
    )
    .sort(
      (a, b) =>
        (asc ? 1 : -1) *
        (sort === "name"
          ? a.name.localeCompare(b.name)
          : sort === "size"
            ? a.size - b.size
            : a.time - b.time),
    );
  const chosen = visible.filter((e) => selected.has(e.id));
  const sum = (list: Item[], allocated = false) =>
    bytes(list.reduce((v, e) => v + (allocated ? e.allocated : e.size), 0));
  const disabled = busy || working || loading;
  const volumes = Array.from(new Set(items.map((e) => e.drive))).sort();
  async function execute(p: Pending) {
    lock(true);
    try {
      if (p.kind === "retention") {
        const summary = await call<Operation | null>("retention", {
          confirmed: true,
          days: p.days,
        });
        if (summary && (summary.count || summary.failed)) finish(summary);
      } else
        finish(
          await call<Operation>(p.kind, {
            ids: p.items.map((e) => e.id),
            permanentConfirmed: p.kind === "purge",
          }),
        );
      ask(undefined);
      await read();
      reload();
    } catch (e) {
      fail(e);
    } finally {
      lock(false);
    }
  }
  return (
    <div className="vault">
      <section className="panel pad">
        <div className="row">
          <span className="tile">
            <VaultIcon />
          </span>
          <div className="grow">
            <h2>
              {sum(items, true)} · {num(items.length)} {t("items")}
            </h2>
            <small>{t("disk_space_used_no_size_limit")}</small>
          </div>
          <button
            className="danger"
            disabled={disabled || !items.length}
            onClick={() => ask({ kind: "purge", items })}
          >
            <Trash2 />
            {t("empty_smart_vault")}
          </button>
        </div>
        {volumes.length > 0 && (
          <div className="row volumes">
            <button
              className={!drive ? "chosen" : ""}
              onClick={() => setDrive("")}
            >
              {t("all_drives")}
            </button>
            {volumes.map((d) => (
              <button
                key={d}
                className={d === drive ? "chosen" : ""}
                onClick={() => setDrive(d)}
              >
                {d} ·{" "}
                {sum(
                  items.filter((e) => e.drive === d),
                  true,
                )}
              </button>
            ))}
          </div>
        )}
      </section>
      <div className="row option">
        <Clock />
        <div className="grow">
          <b>{t("autodelete")}</b>
          <small>
            {t("checked_at_startup_and_hourly_while_the_app_is_run")}
          </small>
        </div>
        <select
          value={days}
          disabled={disabled}
          onChange={(e) => {
            const n = Number(e.target.value);
            const p: Pending = {
              kind: "retention",
              days: n,
              items: items.filter(
                (i) => i.time <= Date.now() / 1000 - n * 86400,
              ),
            };
            if (n) ask(p);
            else void execute(p);
          }}
        >
          <option value="0">{t("off")}</option>
          {[7, 14, 30].map((d) => (
            <option key={d} value={d}>
              {d} {t("days")}
            </option>
          ))}
        </select>
      </div>
      <div className="row tools">
        <label className="search row">
          <Search />
          <input
            value={search}
            onChange={(e) => find(e.target.value)}
            placeholder={t("search_by_path_or_name")}
          />
          {search && (
            <button className="plain" onClick={() => find("")}>
              <X />
            </button>
          )}
        </label>
        <select value={filter} onChange={(e) => setFilter(e.target.value)}>
          <option value="">{t("all_types")}</option>
          <option value="files">{t("files_246")}</option>
          <option value="folders">{t("folders")}</option>
        </select>
        <select
          value={sort}
          onChange={(e) => {
            order(e.target.value);
            page(0);
          }}
        >
          <option value="time">{t("date_moved")}</option>
          <option value="name">{t("name")}</option>
          <option value="size">{t("size")}</option>
        </select>
        <button
          className="icon"
          title={t("sort_direction")}
          onClick={() => {
            toggle(!asc);
            page(0);
          }}
        >
          {asc ? <ArrowUp /> : <ArrowDown />}
        </button>
      </div>
      <section className="panel table">
        <div className="row vhead">
          <input
            type="checkbox"
            checked={chosen.length === visible.length && !!visible.length}
            disabled={!visible.length}
            onChange={(e) =>
              select(new Set(e.target.checked ? visible.map((e) => e.id) : []))
            }
          />
          <b className="grow">{t("select_all_results")}</b>
          <small>{t("moved")}</small>
          <small>{t("size")}</small>
          <span />
        </div>
        {loading || busy ? (
          <div className="center">
            <LoaderCircle className="spin" />
            {t("loading")}
          </div>
        ) : !visible.length ? (
          <div className="center muted">
            {items.length ? t("no_results") : t("smart_vault_is_empty")}
          </div>
        ) : (
          visible.slice(offset, offset + 100).map((e) => (
            <div className="row vrow" key={e.id}>
              <input
                type="checkbox"
                aria-label={e.name}
                checked={selected.has(e.id)}
                onChange={() => {
                  const s = new Set(selected);
                  if (s.has(e.id)) s.delete(e.id);
                  else s.add(e.id);
                  select(s);
                }}
              />
              {e.dir ? <Folder /> : <File />}
              <div className="grow" title={e.path + " · " + date(e.modified)}>
                <b className="cut">{e.name}</b>
                <small className="cut">{e.path}</small>
                {!e.ready && (
                  <small className="yellow">
                    {t("drive_disconnected_or_item_changed")}
                  </small>
                )}
              </div>
              <small>{date(e.time)}</small>
              <small>{bytes(e.size)}</small>
              <span className="row">
                <button
                  className="icon"
                  title={t("restore")}
                  disabled={disabled || !e.ready}
                  onClick={() => ask({ kind: "restore", items: [e] })}
                >
                  <ArchiveRestore />
                </button>
                <button
                  className="icon"
                  title={t("permanent_delete")}
                  disabled={disabled || !e.ready}
                  onClick={() => ask({ kind: "purge", items: [e] })}
                >
                  <Trash2 />
                </button>
              </span>
            </div>
          ))
        )}
        <Pager count={visible.length} offset={offset} set={page} />
      </section>
      {!!chosen.length && (
        <section className="panel row bar">
          <b className="grow">
            {num(chosen.length)} · {sum(chosen)}
          </b>
          <button
            disabled={disabled}
            onClick={() => ask({ kind: "restore", items: chosen })}
          >
            <ArchiveRestore />
            {t("restore")}
          </button>
          <button
            className="danger"
            disabled={disabled}
            onClick={() => ask({ kind: "purge", items: chosen })}
          >
            {t("permanent_delete")}
          </button>
        </section>
      )}
      {pending && (
        <Modal
          title={
            pending.kind === "retention"
              ? t("enable_autodelete")
              : pending.kind === "restore"
                ? t("restore_selected_items")
                : t("delete_permanently")
          }
          close={working ? undefined : () => ask(undefined)}
        >
          <p>
            {pending.kind === "retention" ? (
              <>
                {pending.days}{" "}
                {t("days_expired_items_will_be_deleted_immediately_thi")}
              </>
            ) : pending.kind === "restore" ? (
              t("items_will_return_to_their_original_folders_a_numb")
            ) : (
              t("these_items_will_be_permanently_deleted_this_canno")
            )}
          </p>
          <b>
            {num(pending.items.length)} {t("items_99")} {sum(pending.items)}
          </b>
          <div className="vpaths">
            {pending.items.map((e) => (
              <small className="break" key={e.id}>
                {e.path}
              </small>
            ))}
          </div>
          <div className="row foot">
            <button disabled={working} onClick={() => ask(undefined)}>
              {t("cancel")}
            </button>
            <button
              disabled={working}
              className={pending.kind === "restore" ? "primary" : "danger"}
              onClick={() => execute(pending)}
            >
              {working && <LoaderCircle className="spin" />}
              {pending.kind === "restore"
                ? t("restore")
                : pending.kind === "retention"
                  ? t("enable_autodelete_259")
                  : t("confirm_permanent_deletion")}
            </button>
          </div>
        </Modal>
      )}
      {result && (
        <Modal title={t("operation_summary")} close={() => finish(undefined)}>
          <small>{t("spaceNote")}</small>
          <p>
            {num(result.count)} {t("items_99")} {bytes(result.size)}
            <br />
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
          <div className="vpaths">
            {result.restored?.map((path) => (
              <small key={path} className="break">
                {path}
              </small>
            ))}
            {result.errors.map((e, i) => (
              <small key={i}>{errorText(e)}</small>
            ))}
          </div>
          <div className="row foot">
            <button onClick={() => finish(undefined)}>{t("done")}</button>
          </div>
        </Modal>
      )}
    </div>
  );
}
