import { t, language } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
export type Drive = {
  path: string;
  name: string;
  ty: number;
  ready: boolean;
  free: number;
  total: number;
  trash?: { items: number; size: number };
};
export type Selection = { count: number; size: number };
export type Entry = {
  id: number;
  parent: number;
  path: string;
  name: string;
  time: number;
  access: number;
  size: number;
  ext: string;
  dir: boolean;
  kind: string;
  risk: string;
  app: string;
  hash: string | null;
  keeper: boolean;
  eligible: boolean;
  selected: boolean;
};
export type Page = {
  items: Entry[];
  crumbs: { id: number; path: string; size: number }[];
  count: number;
  selection: Selection;
};
export type History = Selection & {
  time: number;
  action: string;
  path: string;
  detail: string;
};
export type Summary = Selection & {
  history: History[];
  groups: (Selection & { kind: string; allowed: number; available: number })[];
  meta?: { root: string; time: number; skipped: number; hashes: boolean };
};
export type Program = {
  name: string;
  id: string;
  size: number;
  dir: string;
  first: number;
  last: number;
  count: number;
  observed: boolean;
  date: string;
  msi: boolean;
  uninstaller: string | null;
  unused: boolean;
  measured: boolean;
};
export type Progress = {
  phase: number;
  bytes: number;
  count: number;
  done: number;
  total: number;
  skipped: number;
  cancel: boolean;
};
export const call = <T>(op: string, args: object = {}) =>
  invoke<T>("task", { op, args });
export function bytes(n: number) {
  let i = 0;
  while (n >= 1024 && i < 5) {
    n /= 1024;
    i++;
  }
  return (
    n.toLocaleString(language, { maximumFractionDigits: i ? 1 : 0 }) +
    " " +
    [t("b"), t("kb"), t("mb"), t("gb"), t("tb"), t("pb")][i]
  );
}
export const num = (n: number) => n.toLocaleString(language);
export const date = (s: number, short = false) =>
  s > 0
    ? new Date(s * 1000).toLocaleString(language, {
        dateStyle: "short",
        timeStyle: short ? undefined : "short",
      })
    : t("no_data");
export const colors = [
  "#6384ff",
  "#9169f9",
  "#41b6ec",
  "#2ac7aa",
  "#f3a856",
  "#ed7893",
  "#4279d9",
  "#8579df",
  "#48c1d3",
  "#ef9475",
  "#69b67e",
  "#9e85ed",
];
export function dictionaries() {
  const safety: Record<string, string> = {
    green: t("low_risk"),
    yellow: t("review_required"),
    red: t("protected"),
    gray: t("unknown"),
  };
  const labels: Record<string, string> = {
    temp: t("temporary_files"),
    cache: t("application_cache"),
    logs: t("old_logs"),
    installer: t("installers"),
    remnant: t("possible_application_leftovers"),
    large: t("large_old_files"),
    dupes: t("duplicates"),
    folder: t("folder"),
    tempFolder: t("temporary_folder"),
    program: t("application_files"),
    personal: t("personal_data"),
    system: t("system_files"),
    protected: t("protected_items"),
    other: t("other_files"),
    junk: t("all_findings"),
    allowed: t("eligible_for_cleanup"),
  };
  const reasons: Record<string, string[]> = {
    temp: [
      t("intermediate_data_in_a_temporary_directory"),
      t("applications_may_leave_data_behind_after_a_session"),
      t("work_in_progress_could_be_lost_close_the_applicati"),
    ],
    cache: [
      t("a_local_copy_of_resources_in_an_application_cache"),
      t("cached_responses_speed_up_loading_the_rule_checks_"),
      t("the_application_will_need_to_download_these_resour"),
    ],
    installer: [
      t("a_likely_installation_package_in_downloads"),
      t("saved_at_least_30_days_ago_possibly_left_over_afte"),
      t("you_will_need_another_copy_to_reinstall_the_softwa"),
    ],
    logs: [
      t("a_diagnostic_entry_in_an_applications_logs_folder"),
      t("the_log_has_not_changed_for_at_least_a_month_appli"),
      t("you_may_lose_information_needed_for_troubleshootin"),
    ],
    remnant: [
      t("an_inactive_appdata_folder_with_no_matching_instal"),
      t("no_recorded_access_or_changes_for_at_least_90_days"),
      t("this_folder_may_contain_settings_or_saved_progress"),
    ],
    large: [
      t("a_file_of_at_least_512_mb_without_recorded_access_"),
      t("the_content_is_large_windows_may_not_update_the_la"),
      t("this_may_be_the_only_copy_view_only"),
    ],
    tempFolder: [
      t("a_folder_inside_a_temporary_directory"),
      t("temporary_application_files"),
      t("all_contents_are_checked_before_moving_the_folder_"),
    ],
    folder: [
      t("a_directory_of_files_and_subfolders"),
      t("the_total_size_of_accessible_files_inside"),
      t("deleting_a_folder_affects_all_its_contents_this_fo"),
    ],
    program: [
      t("an_item_in_an_installed_applications_directory"),
      t("this_program_stores_its_components_or_resources_he"),
      t("the_program_may_stop_working_use_its_uninstaller"),
    ],
    personal: [
      t("a_personal_file_type_or_a_protected_user_folder"),
      t("documents_projects_media_or_backups_take_up_this_s"),
      t("personal_data_may_be_lost_cleanup_is_blocked"),
    ],
    system: [
      t("a_windows_component_or_an_item_in_a_protected_loca"),
      t("system_components_and_service_data_are_stored_here"),
      t("deleting_this_item_could_disrupt_windows_or_applic"),
    ],
    protected: [
      t("protected_attributes_or_a_critical_component"),
      t("may_contain_application_settings_or_data"),
      t("data_loss_is_possible_cleanup_is_blocked"),
    ],
    other: [
      t("the_purpose_could_not_be_verified"),
      t("the_size_reflects_the_content_length_no_reliable_s"),
      t("the_effects_are_unknown_cleanup_is_blocked"),
    ],
  };
  return { safety, labels, reasons };
}
