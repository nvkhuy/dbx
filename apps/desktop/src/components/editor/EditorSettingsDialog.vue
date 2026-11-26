<script setup lang="ts">
import ToolbarSettingsList from "@/components/editor/ToolbarSettingsList.vue";
import { TOOLBAR_SETTINGS_GROUPS, toolbarGroupOrder, replaceToolbarItemOrder, mergeToolbarItemOrder, type ToolbarSettingsGroup, type ToolbarItemKey, type ToolbarMenuItemKey } from "@/lib/settings/toolbarCustomization";
import { SIDEBAR_HOVER_DELAY_MIN, SIDEBAR_HOVER_DELAY_MAX, normalizeSidebarHoverDelay } from "@/lib/sidebar/sidebarHoverSettings";
import { HISTORY_RETENTION_LIMITS, useHistoryRetentionSetting } from "@/composables/useHistoryRetentionSetting";
import { ref, watch, shallowRef, computed, onMounted, onUnmounted, nextTick } from "vue";
import type { Ref } from "vue";
import type { EditorView as EditorViewType } from "@codemirror/view";
import { useI18n } from "vue-i18n";
import SidebarActivationSettings from "@/components/editor/SidebarActivationSettings.vue";
import { translateBackendError } from "@/i18n/backend-errors";
import { MAX_CONNECT_TIMEOUT_SECS, MAX_QUERY_TIMEOUT_SECS } from "@/lib/connection/timeoutLimits";
import {
  AlertTriangle,
  ArrowLeft,
  History,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  CircleHelp,
  Cloud,
  Code,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  Eye,
  Filter,
  Globe,
  GripVertical,
  HardDrive,
  Keyboard,
  Loader2,
  LogOut,
  Moon,
  PackageSearch,
  Palette,
  PanelLeft,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Settings,
  Sun,
  Star,
  SunMoon,
  Table,
  Terminal,
  Trash2,
  Upload,
  X,
} from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import PasswordInput from "@/components/ui/PasswordInput.vue";
import { Label } from "@/components/ui/label";
import { SearchableSelect } from "@/components/ui/searchable-select";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { HelpTooltip, Tooltip, TooltipContent, TooltipTrigger, TooltipProvider } from "@/components/ui/tooltip";
import {
  useSettingsStore,
  AI_PROVIDER_PRESETS,
  AI_PROVIDER_PARTNER_PRESETS,
  CC_SWITCH_PROVIDER_ID,
  AI_OUTPUT_TOKENS_MAX,
  AI_OUTPUT_TOKENS_MIN,
  EDITOR_THEMES,
  DEFAULT_EDITOR_SETTINGS,
  DEFAULT_DESKTOP_SETTINGS,
  DEFAULT_SIDEBAR_TABLE_PAGE_SIZE,
  DUCKDB_WORKER_MAX_PROCESSES_MAX,
  DUCKDB_WORKER_MAX_PROCESSES_MIN,
  normalizeDuckDbWorkerMaxProcesses,
  normalizeAiEnv,
  normalizeAiHeaders,
  getAiProviderPreset,
  getAiProviderPresetId,
  getAiProviderPresetDefaultEndpoint,
  getAiProviderPresetOption,
  isAiPartnerProviderPreset,
  type AiProvider,
  type AiApiStyle,
  type AiAuthMethod,
  type AiConfiguredModel,
  type AiReasoningLevel,
  type EditorTheme,
  type DesktopIconTheme,
  type InterfaceLayout,
  type DisconnectTabHandlingMode,
  type DeleteConnectionTabHandlingMode,
  type DeepLinkConnectionConfirmMode,
  type DuplicateTabTitleMode,
  type DataTabReuseMode,
  type DataGridFilterEditorView,
  type DataGridToolbarLayout,
  type MultiStatementDefaultView,
  type DefaultExplainView,
  type ResultTabNamingMode,
  type OpenTabsRestoreMode,
  type AppCloseUnsavedTabsMode,
  type SidebarObjectInfoMode,
  type SqlSemanticDiagnosticsMode,
  type SavedSqlOpenTargetMode,
  type AiSqlApplyTargetMode,
  type TabGroupMode,
  type TabGroupRowMode,
  type TabPlacement,
  type ConnectionTabColorScope,
  type TabSortMode,
  type WelcomePageMode,
  type UpdateDownloadSource,
  type UpdateChannel,
  type CsvQuoteMode,
  type CsvNullMode,
  type QueryResultExportFileNameSource,
  type CustomThemeColors,
  type CustomTheme,
  DEFAULT_CUSTOM_THEMES,
  type McpConnectionPolicy,
  type McpGlobalPolicy,
  normalizeMcpGlobalPolicy,
  type ClickTableNavigationTarget,
  type EditorSettings,
  type WebLogoPosition,
  type SnippetTriggerKey,
  type SqlCompletionTriggerMode,
  type SqlCompletionMatchMode,
  type SqlTableCompletionSchemaQualification,
  type TableHoverLookupMode,
  normalizeTabMaxWidth,
  TAB_WRAP_ROW_LIMITS,
  SIDEBAR_INDENT_MIN,
  SIDEBAR_INDENT_MAX,
  SIDEBAR_FONT_SIZE_MIN,
  SIDEBAR_FONT_SIZE_MAX,
  SIDEBAR_DENSITIES,
  isSidebarDensity,
  type SidebarDensity,
  SIDEBAR_CONNECTION_ICON_STYLES,
  isSidebarConnectionIconStyle,
  type SidebarConnectionIconStyle,
  MAX_COMPLETION_AUTO_ACTIVATION_DELAY_MS,
  MIN_COMPLETION_AUTO_ACTIVATION_DELAY_MS,
} from "@/stores/settingsStore";
import { EDITOR_FONT_FAMILY_CSS_VAR, EDITOR_FONT_SIZE_CSS_VAR, createRunStatementButtonDom, loadEditorTheme, editorFontTheme } from "@/lib/editor/editorThemes";
import type { DriverStoreTab } from "@/lib/connection/agentDriverInstallHint";
import ThemeCustomizerDialog from "./ThemeCustomizerDialog.vue";
import DataGridTypeColorSchemeDialog from "@/components/grid/DataGridTypeColorSchemeDialog.vue";
import { DATA_GRID_TYPE_COLOR_SCHEME_AUTO_ID, cloneDataGridTypeColorSchemes, type DataGridTypeColorScheme } from "@/lib/dataGrid/dataGridTypeColorScheme";
import TunnelProfileManager from "@/components/connection/TunnelProfileManager.vue";
import DangerConfirmDialog from "./DangerConfirmDialog.vue";
import { isTauriRuntime } from "@/lib/backend/tauriRuntime";
import { useTheme } from "@/composables/useTheme";
import { copyToClipboard, readTextFromClipboard } from "@/lib/common/clipboard";
import { clearDebugLogs as clearStoredDebugLogs, downloadDebugLogs, getDebugLogBundleText } from "@/lib/backend/debugLog";
import {
  aiTestConnection,
  loadCcSwitchAiConfigs,
  loadMagpieAiConfigs,
  checkMcpServerStatus,
  checkMcpKeychainAccess,
  authorizeMcpKeychain,
  installMcpServer,
  installNativeMcpServer,
  uninstallMcpServer,
  uninstallNpmMcpServer,
  loadMcpHttpServerSettings,
  saveMcpHttpServerSettings,
  mcpHttpServerStatus,
  rotateMcpHttpServerToken,
  loadWebMcpHttpStatus,
  saveWebMcpHttpSettings,
  rotateWebMcpToken,
  forgetSnippetSavedToken,
  forgetSnippetSavedPassphrase,
  forgetWebdavSyncSecretsPassphrase,
  forgetWebdavSavedPassword,
  getAppSupportInfo,
  checkBackgroundImage,
  cloudSyncLocalCatalog,
  localBackupExport,
  localBackupImport,
  localBackupInspect,
  clearBackgroundImage,
  saveBackgroundImage,
  loadMaxAgentTurns,
  saveMaxAgentTurns,
  setShortcutRecording,
  loadMaxRetries,
  saveMaxRetries,
  loadSqlFileUploadMaxBytes,
  saveSqlFileUploadMaxMb,
  saveWebdavSyncSecretsPreference,
  saveWebdavSavedPassword,
  saveSnippetSavedToken,
  saveSnippetSavedPassphrase,
  saveSnippetSyncId,
  retrySnippetLegacyCleanup,
  snippetSyncDownload,
  snippetSyncInspect,
  snippetSyncSettings,
  snippetSyncTest,
  snippetSyncUpload,
  snippetPassphraseStatus,
  snippetTokenStatus,
  webdavPasswordStatus,
  webdavSyncDownload,
  webdavSyncInspect,
  webdavSyncSecretsStatus,
  webdavSyncTest,
  relaunchApp,
  webdavSyncUpload,
  listInstalledAgentsLocal,
  listPlugins,
  loadMcpToolCatalog,
  listPluginMcpViews,
  savePluginMcpGrant,
  loadMcpAccessPolicy,
  resetInvalidMcpAccessPolicy,
  setMcpPluginScopeRule,
  listMcpPluginScopes,
  listDatabases as listMcpTreeDatabases,
  mongoListDatabases as mongoListMcpTreeDatabases,
  redisListDatabases as redisListMcpTreeDatabases,
  type AppSupportInfo,
  type McpHttpServerSettings,
  type McpHttpServerStatus,
  type WebMcpHttpStatus,
  type WebMcpHttpSettings,
  type McpServerStatus,
  type McpKeychainAccess,
  type SnippetProvider,
  type SnippetSyncConfig,
  type SyncSelection,
  type SyncSnapshotCatalog,
  type WebDavConfig,
} from "@/lib/backend/api";
import type { DesktopSettings } from "@/lib/backend/tauri";
import { createModifierDoubleTapShortcutController } from "@/lib/editor/modifierDoubleTapShortcut";
import { eventToModifierOnlyShortcut, eventToShortcut } from "@/lib/editor/keyboardShortcuts";
import { shortcutRecorderAction } from "@/lib/editor/shortcutRecorder";
import {
  SHORTCUT_DEFINITIONS,
  countShortcutConflictPairs,
  filterShortcutConflictsByVisibleIds,
  findCrossScopeShortcutConflicts,
  findShortcutConflict,
  isReservedShortcut,
  normalizeShortcutSettings,
  resolveCapturedShortcutEdit,
  type ShortcutActionId,
  type ShortcutDefinition,
  type ShortcutScope,
} from "@/lib/editor/shortcutRegistry";
import LightTooltip from "@/components/ui/LightTooltip.vue";
import { formatShortcutDisplay, normalizeShortcutSearch } from "@/lib/editor/shortcutDisplay";
import { COLUMN_NAME_COPY_SEPARATOR_LABELS, COLUMN_NAME_COPY_SEPARATOR_OPTIONS, isColumnNameCopySeparator, type ColumnNameCopySeparator } from "@/lib/dataGrid/dataGridColumnNameCopy";
import { normalizeSidebarHiddenTablePrefixes } from "@/lib/sidebar/sidebarTableNameDisplay";
import { normalizeExcludedCompletionItems } from "@/lib/editor/excludedCompletions";
import { normalizeRedisKeyTemplates } from "@/lib/redis/redisKeyTemplates";
import { REDIS_DATABASE_DISPLAY_LIMIT_MIN, REDIS_DATABASE_DISPLAY_LIMIT_MAX, REDIS_DATABASE_DISPLAY_LIMIT_OPTIONS } from "@/lib/redis/redisDatabaseAlias";
import { currentStatementFrameRangeTo } from "@/lib/sql/currentStatementFrame";
import { applySnippetRangeSelection } from "@/lib/sql/snippetRangeSelection";
import { currentStatementFrameLayer } from "@/lib/editor/codemirrorCurrentStatementFrameLayer";
import { buildQueryEditorLineNumbersExtension } from "@/lib/editor/queryEditorLineNumbers";
import { normalizeSqlFormatterSettings, type SqlFormatterSettings } from "@/lib/sql/sqlFormatterConfig";
import { currentExecutableStatementRange, type SqlTextRange } from "@/lib/sql/sqlStatementRanges";
import { executableStatementRangeCacheForDoc, executableStatementRangeStartingAt, type ExecutableStatementRangeCache } from "@/lib/sql/executableStatementRangeCache";
import { EMPTY_TABLE_COLUMN_TEMPLATE_DATA_TYPE, parseTableColumnTemplateFields, TABLE_COLUMN_TEMPLATE_DATABASE_TYPES, tableColumnTemplateRowsToSettings } from "@/lib/table/tableColumnTemplates";
import {
  isModeDependentSubstitutionDatabase,
  normalizeSqlVariableSyntaxOverrides,
  resolveSqlVariableSyntaxToggles,
  SQL_VARIABLE_SYNTAX_DATABASE_TYPES,
  SQL_VARIABLE_SYNTAX_KEYS,
  SQL_VARIABLE_SYNTAX_TOKENS,
  type SqlVariableSyntaxOverrides,
  type SqlVariableSyntaxToggles,
  updateSqlVariableSyntaxToggle,
} from "@/lib/sql/sqlVariableSyntax";
import { getPlatform, isMacOS, isWindows } from "@/lib/backend/platform";
import { combineDataTypeForDatabase, dataTypeLengthInputValue, getDataTypeOptions, getDefaultLengthForType, isDataTypeLengthDisabled, splitDataType } from "@/lib/table/tableStructureEditorState";
import { useToast } from "@/composables/useToast";
import type { ConnectionConfig, InstalledPlugin, DatabaseType, SqlShortcutAction, SqlSnippet } from "@/types/database";
import { uuid } from "@/lib/common/utils";
import { MAX_VSCODE_SNIPPETS_IMPORT_FILE_BYTES, mergeImportedVscodeSnippets, parseVscodeSnippetsFile, readVscodeSnippetsFile, serializeVscodeSnippetsFile, type VscodeSnippetsImportError, type VscodeSnippetsParseResult } from "@/lib/sql/vscodeSnippetsImport";
import { DEFAULT_SQL_SHORTCUT_SELECT_LIMIT } from "@/lib/sql/sqlDialectSelectLimit";
import {
  BUILTIN_SQL_SHORTCUT_COUNT_ID,
  BUILTIN_SQL_SHORTCUT_SELECT_LIMIT_ID,
  canonicalSqlShortcutSql,
  DEFAULT_SQL_SHORTCUTS,
  findSqlShortcutConflicts,
  hasSqlShortcutConflicts as sqlShortcutsHaveConflicts,
  isBuiltinSqlShortcut,
  mergeDefaultSqlShortcuts,
  normalizeSqlShortcutLimit,
  resolveSqlShortcutBody,
  SQL_SHORTCUT_TABLE_TOKEN,
  sqlShortcutDisplaySql,
  deriveSqlShortcutDatabaseTypes,
} from "@/lib/sql/sqlShortcutActions";
import { applySqlShortcutBodyToAllSelected, buildSqlShortcutBodiesForSave, clearSqlShortcutFormDatabaseTypes as clearSqlShortcutFormBodies, switchSqlShortcutEditingDatabaseType, toggleSqlShortcutFormDatabaseType, type SqlShortcutFormBodies } from "@/lib/sql/sqlShortcutFormBodies";
import { DEFAULT_SQL_SNIPPETS } from "@/lib/sql/sqlCompletion";
import AppLogo from "@/components/icons/AppLogo.vue";
import WebLoginCaptchaSetting from "@/components/settings/WebLoginCaptchaSetting.vue";
import SettingsTransferPanel from "@/components/settings/SettingsTransferPanel.vue";
import ScheduledDatabaseBackupSettings from "@/components/backup/ScheduledDatabaseBackupSettings.vue";
import SqlFormatterSettingsPanel from "./SqlFormatterSettingsPanel.vue";
import { APP_CUSTOM_UI_COLOR_DEFS, APP_THEME_PALETTES, type AppCornerStyle, type AppCustomUiColors, type AppThemeAppearance, type AppThemeMode, type AppThemePalette } from "@/lib/app/appTheme";
import { BACKGROUND_IMAGE_DISPLAY_MODES, BACKGROUND_IMAGE_STORAGE_LIMIT_BYTES, defaultBackgroundImageSettings, normalizeBackgroundImageDisplayMode, type BackgroundImageSettings } from "@/lib/app/appBackgroundImage";
import {
  editorSettingsDraftChanged,
  editorSettingsDraftFromSettings,
  editorSettingsDraftPatchFromSettings,
  editorSettingsPatchFromDraft,
  normalizeCompletionAutoActivationDelayDraft,
  normalizeQueryResultMaxRowsDraft,
  normalizeTableOpenPageSizeDraft,
  shouldConfirmEditorSettingsDialogClose,
  type EditorSettingsDraft,
  type EditorSettingsDraftKey,
  type EditorSettingsImportPatch,
} from "@/lib/settings/editorSettingsDraft";
import { applyEditorSettingsDraftToRefs, type EditorSettingsDraftRefMap } from "@/lib/settings/applyEditorSettingsDraft";
import { pickTransferableDesktopSettings, serializeSettingsTransfer, sortTransferCategories, transferCategoryForKey, type SettingsTransferCategoryId, type SettingsTransferExtras, type TransferableDesktopSettings, type TransferableDesktopSettingsKey } from "@/lib/settings/settingsTransfer";
import { useConnectionStore } from "@/stores/connectionStore";
import { useQueryStore } from "@/stores/queryStore";
import { effectiveDatabaseTypeForConnection } from "@/lib/database/jdbcDialect";
import { useSavedSqlStore } from "@/stores/savedSqlStore";
import { useTunnelProfileStore } from "@/stores/tunnelProfileStore";
import { currentLocale, previewLocale, restoreLocalePreview, setLocale, type Locale } from "@/i18n";
import { SETTINGS_SEARCH_DEFINITIONS, TOOLBAR_VISIBILITY_ITEMS, createShortcutSettingsSearchDefinitions, resolveSettingsCategory, resolveSettingsSearchEntries, searchSettings, visibleToolbarVisibilityItems, type SettingsCategory, type SettingsSearchEntry } from "@/lib/settings/settingsSearch";
import { findSettingsSearchHighlightTarget } from "@/lib/settings/settingsSearchHighlight";
import { LOCALE_OPTIONS } from "@/lib/app/localeOptions";
import LocaleFlag from "@/components/icons/LocaleFlag.vue";
import { apiUrl, webPath } from "@/lib/common/webPath";
import { DEFAULT_DATA_GRID_FONT_FAMILY, DEFAULT_UI_FONT_FAMILY, normalizeCustomFontFamilyInput, readableFontFamily, SYSTEM_UI_FONT_FAMILY } from "@/lib/app/appFonts";
import { buildFontFamilyOptions, displayFontFamily, isPresetFontFamily, loadSystemFontNames } from "@/lib/app/fontFamilyOptions";
import { buildAppSupportInfoRows, formatAppSupportInfoForClipboard, type AppSupportInfoLabels } from "@/lib/app/supportInfo";
import { useUiFontFamilyPreview } from "@/composables/useUiFontFamilyPreview";
import { useMeasuredWidth } from "@/composables/useMeasuredWidth";
import { createDelayedPreview } from "@/lib/common/delayedPreview";
import { DateTimePatterns, normalizeSupportedDateTimePattern } from "@/lib/dataGrid/columnFormatter";
import { MAX_RESULT_PAGE_SIZE, MIN_RESULT_PAGE_SIZE } from "@/lib/dataGrid/paginationPageSize";
import { MAX_QUERY_RESULT_MAX_ROWS } from "@/lib/dataGrid/queryResultRowLimit";
import { MAX_EXTERNAL_SQL_EDITOR_FILE_MB, MIN_EXTERNAL_SQL_EDITOR_FILE_MB, clampExternalSqlEditorMaxMbInput } from "@/lib/sql/sqlFileOpen";
import { METADATA_CACHE_HARD_MAX_MEMORY_MB, METADATA_CACHE_MIN_MEMORY_MB, normalizeMetadataCacheMemoryMb } from "@/lib/metadata/metadataRuntimeCache";
import { databaseManifestEntry, manifestDatabaseTypes } from "@/lib/database/databaseDriverManifest";
import { buildConnectionGroupIdPathMap, connectionGroupDestinationRows } from "@/lib/sidebar/sidebarLayout";

const { t, locale } = useI18n();
const { toast } = useToast();
const settingsStore = useSettingsStore();
const historyRetention = useHistoryRetentionSetting();
const { draft: editHistoryRetentionLimit, loaded: historyRetentionLoaded, loading: historyRetentionLoading, saving: historyRetentionSaving, loadError: historyRetentionLoadError } = historyRetention;
const connectionStore = useConnectionStore();
const queryStore = useQueryStore();
const hasSqlServerConnection = computed(() => connectionStore.connections.some((connection) => effectiveDatabaseTypeForConnection(connection) === "sqlserver"));
const savedSqlStore = useSavedSqlStore();
const tunnelProfileStore = useTunnelProfileStore();
const { isDark, themeMode, themePalette, activeCustomUiColors, cornerStyle, setThemeMode, setThemePalette, previewThemePalette, clearThemePalettePreview, setCustomUiColors, resetCustomUiColors, setCornerStyle } = useTheme();
const { previewUiFontFamily, clearUiFontFamilyPreview } = useUiFontFamilyPreview();
const APPEARANCE_POINTER_PREVIEW_DELAY_MS = 80;
const themePaletteOptionPreview = createDelayedPreview<AppThemePalette>(previewThemePalette, APPEARANCE_POINTER_PREVIEW_DELAY_MS);
const uiFontOptionPreview = createDelayedPreview<string>(previewUiFontFamily, APPEARANCE_POINTER_PREVIEW_DELAY_MS);
const localeOptionPreview = createDelayedPreview<Locale>((value) => void previewLocale(value), APPEARANCE_POINTER_PREVIEW_DELAY_MS);

function updateCustomUiColor(key: keyof AppCustomUiColors, value: string) {
  setCustomUiColors({ ...activeCustomUiColors.value, [key]: value });
}

function onThemePaletteSelect(value: unknown) {
  if (typeof value !== "string") return;
  themePaletteOptionPreview.cancel();
  setThemePalette(value as AppThemePalette);
}

function onThemePaletteOpenChange(open: boolean) {
  if (!open) clearThemePaletteOptionPreview();
}

function scheduleThemePalettePreview(value: AppThemePalette) {
  themePaletteOptionPreview.schedule(value);
}

function previewThemePaletteOption(value: AppThemePalette) {
  themePaletteOptionPreview.runNow(value);
}

function clearThemePaletteOptionPreview() {
  themePaletteOptionPreview.cancel();
  clearThemePalettePreview();
}

function scheduleUiFontOptionPreview(value: string) {
  uiFontOptionPreview.schedule(value);
}

function previewUiFontOption(value: string | undefined) {
  if (value) uiFontOptionPreview.runNow(value);
}

function restoreUiFontFamilyPreview() {
  uiFontOptionPreview.cancel();
  previewUiFontFamily(editUiFontFamily.value);
}

function clearUiFontOptionPreview() {
  uiFontOptionPreview.cancel();
  clearUiFontFamilyPreview();
}

function onUiFontFamilyOpenChange(open: boolean) {
  if (open) {
    void loadSystemFontOptions();
  } else {
    restoreUiFontFamilyPreview();
  }
}

function previewLocaleOption(locale: Locale) {
  localeOptionPreview.runNow(locale);
}

function scheduleLocaleOptionPreview(locale: Locale) {
  localeOptionPreview.schedule(locale);
}

function restoreLocaleOptionPreview() {
  localeOptionPreview.cancel();
  void restoreLocalePreview();
}

function onLocaleOpenChange(open: boolean) {
  if (!open) restoreLocaleOptionPreview();
}

const appThemePaletteOptions = computed((): Array<{ value: AppThemePalette; label: string; previewColor: string }> =>
  APP_THEME_PALETTES.map((palette) => ({
    value: palette.value,
    label: t(palette.labelKey),
    previewColor: palette.previewColor,
  })),
);
const selectedThemePaletteOption = computed(() => appThemePaletteOptions.value.find((option) => option.value === themePalette.value) ?? appThemePaletteOptions.value[0]);
const selectedLocaleOption = computed(() => LOCALE_OPTIONS.find((locale) => locale.value === currentLocale()) ?? LOCALE_OPTIONS[0]);
const appThemeModeOptions = computed(() => [
  { value: "light" as AppThemeMode, label: t("toolbar.themeLight"), icon: Sun },
  { value: "dark" as AppThemeMode, label: t("toolbar.themeDark"), icon: Moon },
  {
    value: "system" as AppThemeMode,
    label: t("toolbar.themeSystem"),
    icon: SunMoon,
  },
]);
const appCornerStyleOptions = computed(() => [
  {
    value: "none" as AppCornerStyle,
    label: t("settings.cornerStyleNone"),
    previewRadius: "0px",
  },
  {
    value: "small" as AppCornerStyle,
    label: t("settings.cornerStyleSmall"),
    previewRadius: "4px",
  },
  {
    value: "large" as AppCornerStyle,
    label: t("settings.cornerStyleLarge"),
    previewRadius: "10px",
  },
]);

const props = defineProps<{
  open?: boolean;
  variant?: "dialog" | "page";
  initialTab?: string;
  initialSection?: string;
  navigationRequestId?: number;
  aiConfigDraft?: unknown;
  aiConfigRequestId?: number;
  appVersion?: string;
  checkingUpdates?: boolean;
  updatingAllUpdates?: boolean;
  appUpdateAvailable?: boolean;
  appUpdateVersion?: string;
  driverUpdateCount?: number;
  jdbcUpdateAvailable?: boolean;
  mcpUpdateAvailable?: boolean;
  pluginUpdateCount?: number;
}>();

const emit = defineEmits<{
  "update:open": [value: boolean];
  "check-updates": [];
  "update-all": [];
  "open-driver-store": [target?: DriverStoreTab];
  "open-plugin-center": [];
  "open-cc-switch-plugin-center": [];
  "open-mcp-settings": [];
  "open-update-center": [];
  "ai-config-deep-link-handled": [];
  logout: [];
}>();

const hasAnyUpdate = computed(() => Boolean(props.appUpdateAvailable || (props.driverUpdateCount || 0) > 0 || props.jdbcUpdateAvailable || props.mcpUpdateAvailable || (props.pluginUpdateCount || 0) > 0));
const updateCheckItemKeys = ["app", "drivers", "jdbc", "mcp", "plugins"] as const;
type UpdateCheckItem = (typeof updateCheckItemKeys)[number];
const updateCheckLoading = ref<Record<UpdateCheckItem, boolean>>({ app: false, drivers: false, jdbc: false, mcp: false, plugins: false });
let updateCheckRevealTimers: ReturnType<typeof setTimeout>[] = [];
let updateCheckWasActive = false;

watch(
  () => props.checkingUpdates,
  (checking) => {
    for (const timer of updateCheckRevealTimers) clearTimeout(timer);
    updateCheckRevealTimers = [];
    if (checking) {
      updateCheckWasActive = true;
      for (const key of updateCheckItemKeys) updateCheckLoading.value[key] = true;
      return;
    }
    if (!updateCheckWasActive) return;
    updateCheckWasActive = false;
    updateCheckItemKeys.forEach((key, index) => {
      updateCheckRevealTimers.push(
        setTimeout(() => {
          updateCheckLoading.value[key] = false;
        }, index * 120),
      );
    });
  },
  { immediate: true },
);

onUnmounted(() => {
  for (const timer of updateCheckRevealTimers) clearTimeout(timer);
});

const isSettingsPage = computed(() => props.variant === "page");
const settingsVisible = computed(() => isSettingsPage.value || props.open === true);
const settingsRootComponent = computed(() => (isSettingsPage.value ? "div" : Dialog));
const settingsRootProps = computed(() => (isSettingsPage.value ? {} : { open: props.open === true }));
const settingsRootClass = computed(() => (isSettingsPage.value ? "h-full min-h-0 overflow-hidden bg-background" : ""));
const settingsContentComponent = computed(() => (isSettingsPage.value ? "div" : DialogContent));
const settingsContentClass = computed(() =>
  isSettingsPage.value ? "flex h-full min-h-0 flex-col gap-4 overflow-hidden bg-background p-4" : "h-[min(660px,calc(var(--dbx-viewport-height)-80px))] !max-w-[min(920px,calc(100vw-32px))] grid-rows-[auto_minmax(0,1fr)_auto] gap-3 p-4 sm:!max-w-[min(920px,calc(100vw-48px))]",
);
const settingsTitleComponent = computed(() => (isSettingsPage.value ? "h2" : DialogTitle));

const showUnsavedSettingsCloseConfirm = ref(false);

function finishSettingsClose(nextOpen: boolean) {
  emit("update:open", nextOpen);
}

function requestCloseSettings(nextOpen: boolean) {
  if (shouldConfirmEditorSettingsDialogClose(nextOpen, hasChanges())) {
    showUnsavedSettingsCloseConfirm.value = true;
    return;
  }
  finishSettingsClose(nextOpen);
}

function onSettingsRootOpenChange(value: boolean) {
  if (isSettingsPage.value) return;
  requestCloseSettings(value);
}

function closeSettings() {
  requestCloseSettings(false);
}

defineExpose({ requestClose: closeSettings, applySettingsFromShortcut });

function cancelUnsavedSettingsClose() {
  showUnsavedSettingsCloseConfirm.value = false;
}

function discardUnsavedSettingsAndClose() {
  showUnsavedSettingsCloseConfirm.value = false;
  finishSettingsClose(false);
}

interface TableColumnTemplateOverrideRow {
  id: string;
  databaseType: DatabaseType;
  dataType: string;
}

interface TableColumnTemplateGridRow {
  id: string;
  name: string;
  defaultValue: string;
  required: boolean;
  comment: string;
  overrides: TableColumnTemplateOverrideRow[];
}

interface AiEnvRow {
  id: string;
  key: string;
  value: string;
}

interface AiHeaderRow {
  id: string;
  name: string;
  value: string;
}

function tableColumnTemplateRowsFromSettings(lines: readonly string[]): TableColumnTemplateGridRow[] {
  return parseTableColumnTemplateFields([...lines]).map((field) => ({
    id: uuid(),
    name: field.name,
    defaultValue: field.defaultValue ?? "",
    required: !(field.isNullable ?? false),
    comment: field.comment ?? "",
    overrides: Object.entries(field.dataTypesByDatabase).map(([databaseType, dataType]) => ({
      id: uuid(),
      databaseType: databaseType as DatabaseType,
      dataType: dataType === EMPTY_TABLE_COLUMN_TEMPLATE_DATA_TYPE ? "" : dataType,
    })),
  }));
}

function createEmptyTableColumnTemplateRow(): TableColumnTemplateGridRow {
  return {
    id: uuid(),
    name: "",
    defaultValue: "",
    required: true,
    comment: "",
    overrides: [],
  };
}

// Local edit state
const editFontFamily = ref(settingsStore.editorSettings.fontFamily);
const editFontSize = ref(settingsStore.editorSettings.fontSize);
const editAiFontFamily = ref(settingsStore.editorSettings.aiFontFamily);
const editAiFontSize = ref<number | string>(settingsStore.editorSettings.aiFontSize);
const aiTypographySaving = ref(false);
const editTableFontFamily = ref(settingsStore.editorSettings.tableFontFamily);
const editUiFontFamily = ref(settingsStore.editorSettings.uiFontFamily);
const editUiScale = ref(settingsStore.editorSettings.uiScale);
const editFontSmoothing = ref(settingsStore.editorSettings.fontSmoothing);
const editTheme = ref(settingsStore.editorSettings.theme);
const editBackgroundImage = ref<BackgroundImageSettings>(cloneBackgroundImageDraft(settingsStore.editorSettings.backgroundImage));
const backgroundImageTransparencyPercent = computed(() => Math.round((1 - editBackgroundImage.value.opacity) * 100));
const backgroundImageFileMissing = ref(false);
// Set when the draft clears a configured image; the stored copy is only
// deleted once the change is actually applied.
let pendingBackgroundImageCleanup: string | null = null;
const editCustomThemes = ref<CustomTheme[]>([...(settingsStore.editorSettings.customThemes.length > 0 ? settingsStore.editorSettings.customThemes : DEFAULT_CUSTOM_THEMES)]);
const editActiveCustomThemeId = ref(settingsStore.editorSettings.activeCustomThemeId);
const editDataGridTypeColorSchemes = ref<DataGridTypeColorScheme[]>(cloneDataGridTypeColorSchemes(settingsStore.editorSettings.dataGridTypeColorSchemes));
const editActiveDataGridTypeColorSchemeId = ref(settingsStore.editorSettings.activeDataGridTypeColorSchemeId);
const showThemeCustomizer = ref(false);
const showDataGridTypeColorScheme = ref(false);
const editExecuteMode = ref(settingsStore.editorSettings.executeMode);
const editDefaultTransactionMode = ref(settingsStore.editorSettings.defaultTransactionMode);
const editKeepExplicitTransactionInAutoCommit = ref(settingsStore.editorSettings.keepExplicitTransactionInAutoCommit);
// 全局连接/查询超时（秒）：与连接编辑对话框「全局」档共用同一落盘字段，查询超时 0 表示不限制（#13233）。
const editGlobalConnectTimeoutSecs = ref(settingsStore.editorSettings.globalConnectTimeoutSecs);
const editGlobalQueryTimeoutSecs = ref(settingsStore.editorSettings.globalQueryTimeoutSecs);
const editShortcuts = ref(normalizeShortcutSettings(settingsStore.editorSettings.shortcuts));
function translateWithExecuteShortcut(key: string): string {
  return t(key, { shortcut: formatShortcutDisplay(editShortcuts.value.executeSql) });
}
const executeModeLabel = computed(() => t("settings.executeMode"));
const executeModeDescription = computed(() => translateWithExecuteShortcut("settings.executeModeDescription"));
const editExecuteAllOnBlankLine = ref(settingsStore.editorSettings.executeAllOnBlankLine);
const editShowExecutionTargetPicker = ref(settingsStore.editorSettings.showExecutionTargetPicker);
const editShowStatementRunButtons = ref(settingsStore.editorSettings.showStatementRunButtons);
const editLocateCursorOnGutterExecute = ref(settingsStore.editorSettings.locateCursorOnGutterExecute);
const editShowLineNumbers = ref(settingsStore.editorSettings.showLineNumbers);
const editShowCurrentStatementFrame = ref(settingsStore.editorSettings.showCurrentStatementFrame);
const editShowInsertValueHints = ref(settingsStore.editorSettings.showInsertValueHints);
const editShowConnectionGroupPath = ref(settingsStore.editorSettings.showConnectionGroupPath);
const editAutoAliasTables = ref(settingsStore.editorSettings.autoAliasTables);
const editQualifyColumnCompletions = ref(settingsStore.editorSettings.qualifyColumnCompletions);
const editBatchColumnSelectionIncludeComments = ref(settingsStore.editorSettings.batchColumnSelectionIncludeComments);
const editTableCompletionSchemaQualification = ref<SqlTableCompletionSchemaQualification>(settingsStore.editorSettings.tableCompletionSchemaQualification);
const tableCompletionSchemaQualificationDescription = computed(() => {
  const key = {
    never: "settings.tableCompletionSchemaQualificationNeverDescription",
    collision: "settings.tableCompletionSchemaQualificationCollisionDescription",
    always: "settings.tableCompletionSchemaQualificationAlwaysDescription",
  }[editTableCompletionSchemaQualification.value];
  return t(key);
});
const editInsertSpaceAfterCompletion = ref(settingsStore.editorSettings.insertSpaceAfterCompletion);
const editSqlServerSpaceConfirmsCompletion = ref(settingsStore.editorSettings.sqlServerSpaceConfirmsCompletion);
const editFunctionCompletionIncludeParams = ref(settingsStore.editorSettings.functionCompletionIncludeParams);
const editSequenceCompletionEnabled = ref(settingsStore.editorSettings.sequenceCompletionEnabled);
const showSqlServerSpaceConfirmsCompletion = computed(() => hasSqlServerConnection.value || settingsStore.editorSettings.sqlServerSpaceConfirmsCompletion || editSqlServerSpaceConfirmsCompletion.value);
const editSortCompletionColumnsAlphabetically = ref(settingsStore.editorSettings.sortCompletionColumnsAlphabetically);
const editSelectFirstCompletionOnOpen = ref(settingsStore.editorSettings.selectFirstCompletionOnOpen);
const editCompletionAutoActivationDelayMs = ref<string | number>(settingsStore.editorSettings.completionAutoActivationDelayMs);
const editCompletionTriggerMode = ref<SqlCompletionTriggerMode>(settingsStore.editorSettings.completionTriggerMode);
const editCompletionMatchMode = ref<SqlCompletionMatchMode>(settingsStore.editorSettings.completionMatchMode);
const editExcludedCompletionItems = ref(settingsStore.editorSettings.excludedCompletionItems.join("\n"));
const completionMatchModeDescription = computed(() => {
  const key = {
    contains: "settings.completionMatchModeContainsDescription",
    fuzzy: "settings.completionMatchModeFuzzyDescription",
  }[editCompletionMatchMode.value];
  return t(key);
});
const completionTriggerModeDescription = computed(() => {
  const key = {
    manual: "settings.completionTriggerModeManualDescription",
    "require-prefix": "settings.completionTriggerModeRequirePrefixDescription",
    positional: "settings.completionTriggerModePositionalDescription",
  }[editCompletionTriggerMode.value];
  return t(key, { shortcut: formatShortcutDisplay(editShortcuts.value.triggerCompletion) });
});
const editWordWrap = ref(settingsStore.editorSettings.wordWrap);
const editShowWhitespace = ref(settingsStore.editorSettings.showWhitespace);
const editDdlOpenMode = ref<EditorSettings["ddlOpenMode"]>(settingsStore.editorSettings.ddlOpenMode);
const editVimModeEnabled = ref(settingsStore.editorSettings.vimModeEnabled);
const editCaretBrowsingEnabled = ref(settingsStore.editorSettings.caretBrowsingEnabled);
const editDoubleClickStringSelectionMode = ref<EditorSettings["doubleClickStringSelectionMode"]>(settingsStore.editorSettings.doubleClickStringSelectionMode);
const editAutoCloseBrackets = ref(settingsStore.editorSettings.autoCloseBrackets);
const editRestoreSqlFromSourcePasteEnabled = ref(settingsStore.editorSettings.restoreSqlFromSourcePasteEnabled);
const editSqlSemanticDiagnosticsMode = ref<SqlSemanticDiagnosticsMode>(settingsStore.editorSettings.sqlSemanticDiagnosticsMode);
const editSqlSemanticDiagnosticsEnabled = ref(settingsStore.editorSettings.sqlSemanticDiagnosticsEnabled);
const editConfirmDangerousSqlExecution = ref(settingsStore.editorSettings.confirmDangerousSqlExecution);
const editContinueOnErrorOnBatch = ref(settingsStore.editorSettings.continueOnErrorOnBatch);
const editConfirmUnsavedSqlClose = ref(settingsStore.editorSettings.confirmUnsavedSqlClose);
const editAppCloseUnsavedTabsMode = ref<AppCloseUnsavedTabsMode>(settingsStore.editorSettings.appCloseUnsavedTabsMode);
const editSavedSqlOpenTargetMode = ref<SavedSqlOpenTargetMode>(settingsStore.editorSettings.savedSqlOpenTargetMode);
const editAiSqlApplyTargetMode = ref<AiSqlApplyTargetMode>(settingsStore.editorSettings.aiSqlApplyTargetMode);
const editWelcomePageMode = ref<WelcomePageMode>(settingsStore.editorSettings.welcomePageMode);
const editAppLayout = ref(settingsStore.editorSettings.appLayout);
const editWebLogoPosition = ref<WebLogoPosition>(settingsStore.editorSettings.webLogoPosition);
const editTabLayout = ref(settingsStore.editorSettings.tabLayout);
const editTabWrapMaxRows = ref(settingsStore.editorSettings.tabWrapMaxRows);
const editCrossWindowTabDragPreviewEnabled = ref(settingsStore.editorSettings.crossWindowTabDragPreviewEnabled);
const editTabPlacement = ref<TabPlacement>(settingsStore.editorSettings.tabPlacement);
const editColorizeConnectionTabs = ref(settingsStore.editorSettings.colorizeConnectionTabs);
const editColorizeConnectionTabsScope = ref<ConnectionTabColorScope>(settingsStore.editorSettings.colorizeConnectionTabsScope);
const editTabGroupMode = ref<TabGroupMode>(settingsStore.editorSettings.tabGroupMode);
const editTabSortMode = ref<TabSortMode>(settingsStore.editorSettings.tabSortMode);
const editTabMaxWidth = ref<number>(settingsStore.editorSettings.tabMaxWidth);
const editTabDoubleClickAction = ref<EditorSettings["tabDoubleClickAction"]>(settingsStore.editorSettings.tabDoubleClickAction);
const editTabGroupRows = ref<TabGroupRowMode>(settingsStore.editorSettings.tabGroupRows);
const editLinuxFloatingFrameEnabled = ref(settingsStore.desktopSettings.linux_floating_frame_enabled ?? true);
const editShowTrayIcon = ref(settingsStore.desktopSettings.show_tray_icon);
const editQuitOnClose = ref(settingsStore.desktopSettings.quit_on_close);
const desktopCloseBehaviorResetPending = ref(false);
const editIconTheme = ref<DesktopIconTheme>(settingsStore.desktopSettings.icon_theme);
const editDebugLoggingEnabled = ref(settingsStore.desktopSettings.debug_logging_enabled);
const editMetadataCacheMaxMemoryMb = ref(settingsStore.desktopSettings.metadata_cache_max_memory_mb);
const editDuckDbWorkerProcessIsolation = ref(settingsStore.desktopSettings.duckdb_worker_process_isolation);
const editDuckDbWorkerMaxProcesses = ref(settingsStore.desktopSettings.duckdb_worker_max_processes);
const startupDuckDbWorkerProcessIsolation = ref(settingsStore.desktopSettings.duckdb_worker_process_isolation);
const startupDuckDbWorkerMaxProcesses = ref(settingsStore.desktopSettings.duckdb_worker_max_processes);
const duckDbWorkerStartupCaptured = ref(false);
const duckDbRestarting = ref(false);
const editSidebarTablePageSize = ref(settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE);
const debugLogCopied = ref(false);
const debugLogDownloaded = ref(false);
const editShowColumnCommentsInHeader = ref(settingsStore.editorSettings.showColumnCommentsInHeader);
const editDataGridColumnCommentsInInfoArea = ref(settingsStore.editorSettings.dataGridColumnCommentsInInfoArea);
const editShowColumnTypesInHeader = ref(settingsStore.editorSettings.showColumnTypesInHeader);
const editShowColumnHeaderTooltips = ref(settingsStore.editorSettings.showColumnHeaderTooltips);
const editShowResultSourceDatabase = ref(settingsStore.editorSettings.showResultSourceDatabase);
const editResultTabNamingMode = ref<ResultTabNamingMode>(settingsStore.editorSettings.resultTabNamingMode);
const editResultTabPreferComments = ref(settingsStore.editorSettings.resultTabPreferComments);
const editDataGridShowTransposeFieldMetadata = ref(settingsStore.editorSettings.dataGridShowTransposeFieldMetadata);
const editDataGridTransposeMetadataInInfoColumn = ref(settingsStore.editorSettings.dataGridTransposeMetadataInInfoColumn);
const editColorizeDataGridCellTypes = ref(settingsStore.editorSettings.colorizeDataGridCellTypes);
const editShowIndexIndicatorsInHeader = ref(settingsStore.editorSettings.showIndexIndicatorsInHeader);
const editCompactColumnHeaderActions = ref(settingsStore.editorSettings.compactColumnHeaderActions);
const editDataGridQuickEntry = ref(settingsStore.editorSettings.dataGridQuickEntry);
const editDataGridFilterEditorView = ref<DataGridFilterEditorView>(settingsStore.editorSettings.dataGridFilterEditorView);
const editDataGridToolbarLayout = ref<DataGridToolbarLayout>(settingsStore.editorSettings.dataGridToolbarLayout);
const editDataGridKeepFilterEditorExpanded = ref(settingsStore.editorSettings.dataGridKeepFilterEditorExpanded);
const editDataGridOrderByVisible = ref(settingsStore.editorSettings.dataGridOrderByVisible);
const editDataGridWhereRatio = ref(settingsStore.editorSettings.dataGridWhereRatio);
const dataGridFilterViewPreviewExpanded = ref(true);
const editDataGridTextFilterPanelHeight = ref(settingsStore.editorSettings.dataGridTextFilterPanelHeight);
const editDefaultAutoKeepResults = ref(settingsStore.editorSettings.defaultAutoKeepResults);
const editPinResultTabOnClick = ref(settingsStore.editorSettings.pinResultTabOnClick);
const editMultiStatementDefaultView = ref<MultiStatementDefaultView>(settingsStore.editorSettings.multiStatementDefaultView);
const editDefaultExplainView = ref<DefaultExplainView>(settingsStore.editorSettings.defaultExplainView);
const editDataGridAutoTransposeSingleRow = ref(settingsStore.editorSettings.dataGridAutoTransposeSingleRow);
const editDataGridCellDetailButtonVisible = ref(settingsStore.editorSettings.dataGridCellDetailButtonVisible);
const editDataGridCellDetailDialogDefault = ref(settingsStore.editorSettings.dataGridCellDetailDialogDefault);
const editDataGridCrosshairHighlight = ref(settingsStore.editorSettings.dataGridCrosshairHighlight);
const editDataGridCrosshairRowBg = ref(settingsStore.editorSettings.dataGridCrosshairRowBg);
const editDataGridCrosshairColBg = ref(settingsStore.editorSettings.dataGridCrosshairColBg);
const editDataGridStripedRows = ref(settingsStore.editorSettings.dataGridStripedRows);
const editDataGridZebraRowBg = ref(settingsStore.editorSettings.dataGridZebraRowBg);
const editPageSize = ref(settingsStore.editorSettings.pageSize);
const editTableOpenPageSize = ref(settingsStore.editorSettings.tableOpenPageSize);
const editTableOpenSortMode = ref(settingsStore.editorSettings.tableOpenSortMode);
const editTableDatabaseSortDirection = ref(settingsStore.editorSettings.tableDatabaseSortDirection);
const editTableLocalSortDirection = ref(settingsStore.editorSettings.tableLocalSortDirection);
const editQueryResultMaxRowsEnabled = ref(settingsStore.editorSettings.queryResultMaxRowsEnabled);
const editQueryResultMaxRows = ref(settingsStore.editorSettings.queryResultMaxRows);
const editExternalSqlEditorMaxMb = ref(settingsStore.editorSettings.externalSqlEditorMaxMb);
const editInfiniteScroll = ref(settingsStore.editorSettings.infiniteScroll);
const editRegexMaxMatchCount = ref(settingsStore.editorSettings.regexMaxMatchCount);
const editAutoCalculateTotalRows = ref(settingsStore.editorSettings.autoCalculateTotalRows);
const editFlatteningMultiLineText = ref(settingsStore.editorSettings.flatteningMultiLineText);
const editDataGridShowWhitespace = ref(settingsStore.editorSettings.dataGridShowWhitespace);
const editModelGenerationTemplates = ref(settingsStore.editorSettings.modelGenerationTemplates.map((template) => ({ ...template })));
const editTableColumnTemplateRows = ref<TableColumnTemplateGridRow[]>(tableColumnTemplateRowsFromSettings(settingsStore.editorSettings.tableColumnTemplateFields));
const editTableColumnTemplateDatabaseType = ref<DatabaseType>(TABLE_COLUMN_TEMPLATE_DATABASE_TYPES[0] ?? "mysql");
const editSqlVariableSubstitutionEnabled = ref(settingsStore.editorSettings.sqlVariableSubstitutionEnabled);
const editSqlVariableSyntaxOverrides = ref<SqlVariableSyntaxOverrides>(normalizeSqlVariableSyntaxOverrides(settingsStore.editorSettings.sqlVariableSyntaxOverrides));
const editSqlVariableSyntaxDatabaseType = ref<DatabaseType>(SQL_VARIABLE_SYNTAX_DATABASE_TYPES[0] ?? "mysql");

function updateTableOpenPageSizeDraft(value: string | number) {
  editTableOpenPageSize.value = normalizeTableOpenPageSizeDraft(value);
}

function commitCompletionAutoActivationDelayInput() {
  editCompletionAutoActivationDelayMs.value = normalizeCompletionAutoActivationDelayDraft(editCompletionAutoActivationDelayMs.value);
}

function updatePageSizeDraft(value: string | number) {
  editPageSize.value = normalizeTableOpenPageSizeDraft(value);
}

function updateQueryResultMaxRowsInput(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const parsed = Number(input.value);
  if (!Number.isFinite(parsed) || parsed > MAX_QUERY_RESULT_MAX_ROWS) {
    input.value = String(editQueryResultMaxRows.value);
    return;
  }
  const normalized = normalizeQueryResultMaxRowsDraft(input.value);
  if (input.value !== String(normalized)) input.value = String(normalized);
  editQueryResultMaxRows.value = normalized;
}

function updateExternalSqlEditorMaxMbInput(event: Event) {
  const input = event.currentTarget as HTMLInputElement;
  const parsed = Number(input.value);
  if (!Number.isFinite(parsed) || parsed > MAX_EXTERNAL_SQL_EDITOR_FILE_MB) {
    input.value = String(editExternalSqlEditorMaxMb.value);
    return;
  }
  const normalized = clampExternalSqlEditorMaxMbInput(input.value);
  if (input.value !== String(normalized)) input.value = String(normalized);
  editExternalSqlEditorMaxMb.value = normalized;
}

const currentSqlVariableSyntaxCompatibilityMode = computed<string | undefined>(() => {
  const dbType = editSqlVariableSyntaxDatabaseType.value;
  if (!isModeDependentSubstitutionDatabase(dbType)) return undefined;

  const activeTab = queryStore.tabs.find((tab) => tab.id === queryStore.activeTabId);
  if (activeTab?.connectionId) {
    const activeConn = connectionStore.getConfig(activeTab.connectionId);
    const connDbType = activeConn ? (effectiveDatabaseTypeForConnection(activeConn) ?? activeConn.db_type) : undefined;
    if (connDbType === dbType) {
      if (dbType === "opengauss" || dbType === "gaussdb") {
        return connectionStore.databaseCompatibilityMode(activeTab.connectionId, activeTab.database || activeConn?.database);
      }
      if (dbType === "kingbase") {
        return activeConn?.database_info?.compatibilityMode;
      }
    }
  }

  if (connectionStore.activeConnectionId) {
    const activeConn = connectionStore.getConfig(connectionStore.activeConnectionId);
    const connDbType = activeConn ? (effectiveDatabaseTypeForConnection(activeConn) ?? activeConn.db_type) : undefined;
    if (activeConn && connDbType === dbType) {
      if (dbType === "opengauss" || dbType === "gaussdb") {
        return connectionStore.databaseCompatibilityMode(activeConn.id, activeConn.database);
      }
      if (dbType === "kingbase") {
        return activeConn.database_info?.compatibilityMode;
      }
    }
  }

  const conn = connectionStore.connections.find((c) => (effectiveDatabaseTypeForConnection(c) ?? c.db_type) === dbType);
  if (conn) {
    if (dbType === "opengauss" || dbType === "gaussdb") {
      return connectionStore.databaseCompatibilityMode(conn.id, conn.database);
    }
    if (dbType === "kingbase") {
      return conn.database_info?.compatibilityMode;
    }
  }

  return undefined;
});

function sqlVariableSyntaxToggle(key: keyof SqlVariableSyntaxToggles): boolean {
  return resolveSqlVariableSyntaxToggles(editSqlVariableSyntaxOverrides.value, editSqlVariableSyntaxDatabaseType.value, true, currentSqlVariableSyntaxCompatibilityMode.value)[key];
}

function setSqlVariableSyntaxToggle(key: keyof SqlVariableSyntaxToggles, value: boolean) {
  editSqlVariableSyntaxOverrides.value = updateSqlVariableSyntaxToggle(editSqlVariableSyntaxOverrides.value, editSqlVariableSyntaxDatabaseType.value, key, value, currentSqlVariableSyntaxCompatibilityMode.value);
}
const tableColumnTemplateSectionRef = ref<HTMLElement | null>(null);
const draggedTableColumnTemplateRowId = ref<string | null>(null);
let tableColumnTemplatePointerDragCleanup: (() => void) | null = null;
const editSqlFormatter = ref<SqlFormatterSettings>(normalizeSqlFormatterSettings(settingsStore.editorSettings.sqlFormatter));
const sqlFormatterConfigValid = ref(true);
const editingShortcutId = ref<ShortcutActionId | null>(null);
const modifierDoubleTapRecorder = createModifierDoubleTapShortcutController();
watch(editingShortcutId, () => modifierDoubleTapRecorder.reset(), { flush: "sync" });
const editSidebarActivation = ref(settingsStore.editorSettings.sidebarActivation);
const editSidebarColumnDoubleClickAction = ref(settingsStore.editorSettings.sidebarColumnDoubleClickAction);
const editSidebarObjectDisplay = ref(settingsStore.editorSettings.sidebarObjectDisplay);
const editSidebarSimpleHideIndexes = ref(settingsStore.editorSettings.sidebarSimpleHideIndexes);
const sidebarObjectDisplayHelp = ref<"grouped" | "simple" | null>(null);
const dataTabReuseModeHelp = ref<DataTabReuseMode | null>(null);
const editRoutineSourceOpenMode = ref(settingsStore.editorSettings.routineSourceOpenMode);
const editSidebarTableSearchEnabled = ref(settingsStore.editorSettings.sidebarTableSearchEnabled);
const editSidebarSearchOpenedDatabasesOnly = ref(settingsStore.editorSettings.sidebarSearchOpenedDatabasesOnly);
const editAutoSelectActiveSidebarNode = ref(settingsStore.editorSettings.autoSelectActiveSidebarNode);
const editSidebarPinDefaultDatabase = ref(settingsStore.editorSettings.sidebarPinDefaultDatabase);
const editSidebarBrowseObjectsOnDatabaseActivation = ref(settingsStore.editorSettings.sidebarBrowseObjectsOnDatabaseActivation);
const editSidebarAutoExpandOnDatabaseActivation = ref(settingsStore.editorSettings.sidebarAutoExpandOnDatabaseActivation);
const editSidebarTableClickNavigation = ref(settingsStore.editorSettings.sidebarTableClickNavigation);
const editOpenTabsRestoreMode = ref<OpenTabsRestoreMode>(settingsStore.editorSettings.openTabsRestoreMode);
const editAutoReloadRestoredDataTabsOnOpen = ref(settingsStore.editorSettings.autoReloadRestoredDataTabsOnOpen);
const editDisconnectTabHandlingMode = ref<DisconnectTabHandlingMode>(settingsStore.editorSettings.disconnectTabHandlingMode);
const editDeleteConnectionTabHandlingMode = ref<DeleteConnectionTabHandlingMode>(settingsStore.editorSettings.deleteConnectionTabHandlingMode);
const editRememberConnectionDatabaseOnDelete = ref(settingsStore.editorSettings.rememberConnectionDatabaseOnDelete);
const editDeepLinkConnectionConfirmMode = ref<DeepLinkConnectionConfirmMode>(settingsStore.editorSettings.deepLinkConnectionConfirmMode);
const editDuplicateTabTitleMode = ref<DuplicateTabTitleMode>(settingsStore.editorSettings.duplicateTabTitleMode);
// 「记住的连接名 → 数据库」是累积数据而非偏好设置，不进弹窗草稿；这里直接读写 store，
// 让清除操作立即生效，不受弹窗的保存/取消影响。
const rememberedConnectionDatabaseCount = computed(() => Object.keys(settingsStore.editorSettings.rememberedConnectionDatabases).length);

function clearRememberedConnectionDatabases() {
  settingsStore.clearRememberedConnectionDatabases();
}
const editDataTabReuseMode = ref<DataTabReuseMode>(settingsStore.editorSettings.dataTabReuseMode);
const editOpenDataTabsNextToActive = ref(settingsStore.editorSettings.openDataTabsNextToActive);
const editOpenTablesInDetachedWindow = ref(settingsStore.editorSettings.openTablesInDetachedWindow);
const editPrefillNewQueryWithSelect = ref(settingsStore.editorSettings.prefillNewQueryWithSelect);
const editOpenQueryOnConnectionOpen = ref(settingsStore.editorSettings.openQueryOnConnectionOpen);
const editGenerateSqlIncludeDatabaseName = ref(settingsStore.editorSettings.generateSqlIncludeDatabaseName);
const editGenerateSqlQuoteIdentifiers = ref(settingsStore.editorSettings.generateSqlQuoteIdentifiers);
const editFormatSqlOnSqlFileSave = ref(settingsStore.editorSettings.formatSqlOnSqlFileSave);
const editShowTableDdlHoverPreview = ref(settingsStore.editorSettings.showTableDdlHoverPreview);
const editTableHoverLookupMode = ref<TableHoverLookupMode>(settingsStore.editorSettings.tableHoverLookupMode);
const tableHoverLookupModeDescription = computed(() => {
  const key = {
    current: "settings.tableHoverLookupModeCurrentDescription",
    fallback: "settings.tableHoverLookupModeFallbackDescription",
    always: "settings.tableHoverLookupModeAlwaysDescription",
  }[editTableHoverLookupMode.value];
  return t(key);
});
const editClickTableNavigationTarget = ref<ClickTableNavigationTarget>(settingsStore.editorSettings.clickTableNavigationTarget);
const editObjectBrowserAutoOpenDetailPanel = ref(settingsStore.editorSettings.objectBrowserAutoOpenDetailPanel);
const editAutoUpdateApp = ref(settingsStore.editorSettings.autoUpdateApp);
const editAutoUpdateDrivers = ref(settingsStore.editorSettings.autoUpdateDrivers);
const editAutoUpdateJdbc = ref(settingsStore.editorSettings.autoUpdateJdbc);
const editAutoUpdateMcp = ref(settingsStore.editorSettings.autoUpdateMcp);
const editAutoUpdatePlugins = ref(settingsStore.editorSettings.autoUpdatePlugins);
const editSidebarHiddenTablePrefixes = ref(settingsStore.editorSettings.sidebarHiddenTablePrefixes.join("\n"));
const editSidebarCopyTableNameSeparator = ref<ColumnNameCopySeparator>(settingsStore.editorSettings.sidebarCopyTableNameSeparator);
const editSidebarCopyTableNameIncludeSchema = ref(settingsStore.editorSettings.sidebarCopyTableNameIncludeSchema);
const editRedisKeyTemplates = ref(normalizeRedisKeyTemplates(settingsStore.editorSettings.redisKeyTemplates).join("\n"));
const editRedisDatabaseDisplayLimit = ref(settingsStore.editorSettings.redisDatabaseDisplayLimit);
const editSidebarObjectInfoMode = ref<SidebarObjectInfoMode>(settingsStore.editorSettings.sidebarObjectInfoMode);
const editSidebarAllowHorizontalScroll = ref(settingsStore.editorSettings.sidebarAllowHorizontalScroll);
const editSidebarShowConnectionEndpoints = ref(settingsStore.editorSettings.sidebarShowConnectionEndpoints);
const editSidebarHoverEnabled = ref(settingsStore.editorSettings.sidebarHoverEnabled);
const editSidebarHoverDelay = ref(settingsStore.editorSettings.sidebarHoverDelay);
const editSidebarShowTooltips = ref(settingsStore.editorSettings.sidebarShowTooltips);
const editSidebarIndent = ref(settingsStore.editorSettings.sidebarIndent);
const editSidebarFontSize = ref(settingsStore.editorSettings.sidebarFontSize);
const editSidebarDensity = ref<SidebarDensity>(settingsStore.editorSettings.sidebarDensity);
const editSidebarConnectionIconStyle = ref<SidebarConnectionIconStyle>(settingsStore.editorSettings.sidebarConnectionIconStyle);
const editExportBatchSize = ref(settingsStore.editorSettings.exportBatchSize);
const editPreferredExportPath = ref(settingsStore.editorSettings.preferredExportPath);
const editDamengClientBinDir = ref(settingsStore.editorSettings.damengClientBinDir);
const editAutoOpenExportFolder = ref(settingsStore.editorSettings.autoOpenExportFolder);
const editApplyColumnFormattersOnExport = ref(settingsStore.editorSettings.applyColumnFormattersOnExport);
const editCsvWithoutBom = ref(settingsStore.editorSettings.csvWithoutBom);
const editCsvQuoteMode = ref<CsvQuoteMode>(settingsStore.editorSettings.csvQuoteMode);
const editCsvNullMode = ref<CsvNullMode>(settingsStore.editorSettings.csvNullMode);
const editQueryResultExportFileNameSource = ref<QueryResultExportFileNameSource>(settingsStore.editorSettings.queryResultExportFileNameSource);
const editGlobalNumberGrouping = ref(settingsStore.editorSettings.globalNumberGrouping);
const editGlobalDateTimeDisplayFormat = ref(settingsStore.editorSettings.globalDateTimeDisplayFormat);
const editGlobalDateTimeExportFormat = ref(settingsStore.editorSettings.globalDateTimeExportFormat);
const editGlobalDateTimeImportFormat = ref(settingsStore.editorSettings.globalDateTimeImportFormat);
/** Empty first option restores default (raw/auto); avoids using tab-wide "reset defaults". */
const globalDateTimeFormatOptions = ["", ...DateTimePatterns];
function globalDateTimeRawFormatLabel(option: string): string {
  return option || t("settings.dateTimeFormatRaw");
}
function globalDateTimeAutoFormatLabel(option: string): string {
  return option || t("settings.dateTimeFormatAuto");
}
const editExportRowLimitEnabled = ref(settingsStore.editorSettings.exportRowLimitEnabled);
const editExportRowLimit = ref(settingsStore.editorSettings.exportRowLimit);
const editQueryExportKeysetOptimizationEnabled = ref(settingsStore.editorSettings.queryExportKeysetOptimizationEnabled);
const editUpdateDownloadSource = ref<UpdateDownloadSource>(settingsStore.editorSettings.updateDownloadSource);
const editUpdateChannel = ref<UpdateChannel>(settingsStore.editorSettings.updateChannel);
const editToolbarItems = ref({ ...settingsStore.editorSettings.toolbarItems });
const editToolbarItemOrder = ref([...settingsStore.editorSettings.toolbarItemOrder]);
function toolbarGroupItems(group: ToolbarSettingsGroup) {
  const keys = new Set(toolbarGroupOrder(editToolbarItemOrder.value, group));
  return toolbarVisibilityItems.value.filter((item) => keys.has(item.key));
}
function toggleToolbarMenuPin(key: ToolbarMenuItemKey) {
  const pinned = editToolbarItems.value.pinnedMenuItems;
  editToolbarItems.value.pinnedMenuItems = pinned.includes(key) ? pinned.filter((item) => item !== key) : [...pinned, key];
}
// Desktop-only toolbar buttons (always-on-top) can never render in the Web build, so their switches stay out of the Web settings dialog.
const toolbarVisibilityItems = computed(() => visibleToolbarVisibilityItems(TOOLBAR_VISIBILITY_ITEMS, isWeb));
const systemFonts = ref<string[]>([]);
const systemFontsLoading = ref(false);
const systemFontsLoaded = ref(false);
const uiScaleOptions = [0.75, 0.9, 0.95, 1, 1.05, 1.1, 1.15, 1.2, 1.25, 1.5, 1.75];
const fontSearchTriggerClass =
  "h-8 w-full max-w-none justify-between gap-1.5 rounded-md border border-input bg-transparent py-2 pl-2.5 pr-2 text-sm font-normal shadow-none hover:bg-muted/40 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-expanded:bg-transparent dark:bg-input/30 dark:hover:bg-input/50";
const appearanceFontSearchTriggerClass = fontSearchTriggerClass;
const fontSearchTriggerIconClass = "size-4 text-muted-foreground";
const appearanceFontSearchTriggerIconClass = "size-4 text-muted-foreground";
const disconnectTabHandlingModeDescriptionKey = computed(() => {
  switch (editDisconnectTabHandlingMode.value) {
    case "close-tabs":
      return "disconnectTabHandlingModeCloseTabsDescription";
    case "keep-tabs-clear-results":
      return "disconnectTabHandlingModeKeepTabsClearResultsDescription";
    case "keep-tabs-keep-results":
      return "disconnectTabHandlingModeKeepTabsKeepResultsDescription";
  }

  return "disconnectTabHandlingModeCloseTabsDescription";
});
const deleteConnectionTabHandlingModeDescriptionKey = computed(() => {
  switch (editDeleteConnectionTabHandlingMode.value) {
    case "close-tabs":
      return "deleteConnectionTabHandlingModeCloseTabsDescription";
    case "keep-sql-tabs":
      return "deleteConnectionTabHandlingModeKeepSqlTabsDescription";
    case "keep-pinned-sql-tabs":
      return "deleteConnectionTabHandlingModeKeepPinnedSqlTabsDescription";
    case "keep-all-tabs":
      return "deleteConnectionTabHandlingModeKeepAllTabsDescription";
  }

  return "deleteConnectionTabHandlingModeCloseTabsDescription";
});
const deepLinkConnectionConfirmModeDescriptionKey = computed(() => {
  switch (editDeepLinkConnectionConfirmMode.value) {
    case "create":
      return "deepLinkConnectionConfirmModeCreateDescription";
    case "update":
      return "deepLinkConnectionConfirmModeUpdateDescription";
    case "all":
      return "deepLinkConnectionConfirmModeAllDescription";
  }

  return "deepLinkConnectionConfirmModeAlwaysDescription";
});
const duplicateTabTitleModeDescriptionKey = computed(() => (editDuplicateTabTitleMode.value === "connection" ? "duplicateTabTitleModeConnectionDescription" : "duplicateTabTitleModeOrdinalDescription"));
const normalizedEditTableColumnTemplateFields = computed(() => tableColumnTemplateRowsToSettings(editTableColumnTemplateRows.value));
const visibleTableColumnTemplateRows = computed(() =>
  editTableColumnTemplateRows.value.filter((row) => {
    if (row.overrides.length === 0) return true;
    return row.overrides.some((override) => override.databaseType === editTableColumnTemplateDatabaseType.value);
  }),
);

// --- Snippet state ---
function editableSnippet(snippet: SqlSnippet): SqlSnippet {
  return { ...snippet, enabled: snippet.enabled !== false };
}

const editSnippets = ref<SqlSnippet[]>(settingsStore.editorSettings.snippets.map(editableSnippet));
const editSnippetTriggerKey = ref<SnippetTriggerKey>(settingsStore.editorSettings.snippetTriggerKey);

// --- Snippet filter ---
const snippetFilter = ref("");

const visibleSnippets = computed(() => {
  const query = snippetFilter.value.trim().toLocaleLowerCase();
  if (!query) return editSnippets.value;
  return editSnippets.value.filter((snippet) => snippet.label.toLocaleLowerCase().includes(query) || snippet.prefix.toLocaleLowerCase().includes(query) || snippet.body.toLocaleLowerCase().includes(query));
});

// --- Snippet bulk selection ---
const selectedSnippetIds = ref<Set<string>>(new Set());

const selectedSnippetCount = computed(() => editSnippets.value.reduce((count, snippet) => count + (selectedSnippetIds.value.has(snippet.id) ? 1 : 0), 0));
// Select-all follows the current filter (it selects exactly the visible rows);
// rows hidden by the filter keep their selection state.
const allSnippetsSelected = computed(() => visibleSnippets.value.length > 0 && visibleSnippets.value.every((snippet) => selectedSnippetIds.value.has(snippet.id)));

// Anchor for shift range selection: the last plain-clicked checkbox row. It
// never drives rendering, so it does not need to be reactive.
let snippetSelectionAnchorId: string | undefined;
// Whether this click can form a range: the change handler spreads the clicked
// row's post-toggle state across the whole span from the anchor. Nothing here
// is preventDefault'ed — canceled checkbox clicks rebound after the render
// falls back on WebView2, so the range logic rides the native toggle instead:
// whatever the clicked row toggles to, the whole range follows, and the visual
// state can never diverge from the selection set.
let snippetRangeClickPending = false;

function handleSnippetCheckboxClick(event: MouseEvent, snippet: SqlSnippet) {
  snippetRangeClickPending = event.shiftKey && !!applySnippetRangeSelection(selectedSnippetIds.value, visibleSnippets.value, snippetSelectionAnchorId, snippet.id);
  if (!snippetRangeClickPending) snippetSelectionAnchorId = snippet.id;
}

function handleSnippetCheckboxChange(snippet: SqlSnippet, checked: boolean) {
  const pending = snippetRangeClickPending;
  snippetRangeClickPending = false;
  const next = pending ? applySnippetRangeSelection(selectedSnippetIds.value, visibleSnippets.value, snippetSelectionAnchorId, snippet.id, checked) : null;
  if (next) {
    // A range formed: the anchor stays put so further shift-clicks can extend
    // other spans; the anchor row is an endpoint of this span, so its checked
    // state unifies with the span and :checked aligns it on the next render.
    selectedSnippetIds.value = next;
    return;
  }
  // Plain toggle, or a shift-click with no usable anchor (nothing plain-clicked
  // yet, the anchor filtered out or deleted, or the clicked row is the anchor
  // itself)
  const update = new Set(selectedSnippetIds.value);
  if (checked) update.add(snippet.id);
  else update.delete(snippet.id);
  selectedSnippetIds.value = update;
}

function toggleAllSnippetsSelected(checked: boolean) {
  const next = new Set(selectedSnippetIds.value);
  for (const snippet of visibleSnippets.value) {
    if (checked) next.add(snippet.id);
    else next.delete(snippet.id);
  }
  selectedSnippetIds.value = next;
}

function deleteSelectedSnippets() {
  const deletable = editSnippets.value.filter((snippet) => selectedSnippetIds.value.has(snippet.id));
  if (deletable.length === 0) return;
  if (!window.confirm(`Delete ${deletable.length} selected snippet${deletable.length === 1 ? "" : "s"}?`)) return;
  editSnippets.value = editSnippets.value.filter((snippet) => !selectedSnippetIds.value.has(snippet.id));
  selectedSnippetIds.value = new Set();
}

function editableSqlShortcut(action: SqlShortcutAction): SqlShortcutAction {
  const next: SqlShortcutAction = { ...action, enabled: action.enabled !== false };
  if (action.kind === "select-limit" || action.id === BUILTIN_SQL_SHORTCUT_SELECT_LIMIT_ID) {
    next.kind = "select-limit";
    next.limit = normalizeSqlShortcutLimit(action.limit);
    next.sql = canonicalSqlShortcutSql(next);
    delete next.databaseTypes;
    delete next.sqlByDatabaseType;
  } else {
    delete next.kind;
    delete next.limit;
    if (action.sqlByDatabaseType && Object.keys(action.sqlByDatabaseType).length > 0) {
      next.sqlByDatabaseType = { ...action.sqlByDatabaseType };
    } else {
      delete next.sqlByDatabaseType;
    }
    const databaseTypes = deriveSqlShortcutDatabaseTypes(action.databaseTypes?.length ? [...action.databaseTypes] : undefined, next.sqlByDatabaseType);
    if (databaseTypes) next.databaseTypes = databaseTypes;
    else delete next.databaseTypes;
  }
  return next;
}

const editSqlShortcuts = ref<SqlShortcutAction[]>(mergeDefaultSqlShortcuts(settingsStore.editorSettings.sqlShortcuts.map(editableSqlShortcut)));

type SqlShortcutFormState = {
  label: string;
  shortcut: string;
  /** Default fallback template (payload.sql). */
  sql: string;
  /** Textarea content for the current editing context. */
  body: string;
  kind: "template" | "select-limit";
  limit: number;
  databaseTypes: DatabaseType[];
  sqlByDatabaseType: Partial<Record<DatabaseType, string>>;
  editingDatabaseType: DatabaseType | "";
};

function emptySqlShortcutForm(): SqlShortcutFormState {
  const sql = `SELECT * FROM ${SQL_SHORTCUT_TABLE_TOKEN}`;
  return {
    label: "",
    shortcut: "",
    sql,
    body: sql,
    kind: "template",
    limit: DEFAULT_SQL_SHORTCUT_SELECT_LIMIT,
    databaseTypes: [],
    sqlByDatabaseType: {},
    editingDatabaseType: "",
  };
}

function sqlShortcutFormBodies(form: SqlShortcutFormState): SqlShortcutFormBodies {
  return {
    sql: form.sql,
    body: form.body,
    databaseTypes: form.databaseTypes,
    sqlByDatabaseType: form.sqlByDatabaseType,
    editingDatabaseType: form.editingDatabaseType,
  };
}

function patchSqlShortcutFormBodies(next: SqlShortcutFormBodies) {
  sqlShortcutForm.value = {
    ...sqlShortcutForm.value,
    sql: next.sql,
    body: next.body,
    databaseTypes: next.databaseTypes,
    sqlByDatabaseType: next.sqlByDatabaseType,
    editingDatabaseType: next.editingDatabaseType,
  };
}

function currentEditorSettingsDraft(): EditorSettingsDraft {
  return {
    fontFamily: editFontFamily.value,
    fontSize: editFontSize.value,
    tableFontFamily: editTableFontFamily.value,
    uiFontFamily: editUiFontFamily.value,
    uiScale: editUiScale.value,
    fontSmoothing: editFontSmoothing.value,
    theme: editTheme.value,
    backgroundImage: editBackgroundImage.value,
    customThemes: editCustomThemes.value,
    activeCustomThemeId: editActiveCustomThemeId.value,
    executeMode: editExecuteMode.value,
    defaultTransactionMode: editDefaultTransactionMode.value,
    keepExplicitTransactionInAutoCommit: editKeepExplicitTransactionInAutoCommit.value,
    globalConnectTimeoutSecs: editGlobalConnectTimeoutSecs.value,
    globalQueryTimeoutSecs: editGlobalQueryTimeoutSecs.value,
    executeAllOnBlankLine: editExecuteAllOnBlankLine.value,
    showExecutionTargetPicker: editShowExecutionTargetPicker.value,
    showStatementRunButtons: editShowStatementRunButtons.value,
    locateCursorOnGutterExecute: editLocateCursorOnGutterExecute.value,
    showLineNumbers: editShowLineNumbers.value,
    showCurrentStatementFrame: editShowCurrentStatementFrame.value,
    showInsertValueHints: editShowInsertValueHints.value,
    showConnectionGroupPath: editShowConnectionGroupPath.value,
    autoAliasTables: editAutoAliasTables.value,
    qualifyColumnCompletions: editQualifyColumnCompletions.value,
    batchColumnSelectionIncludeComments: editBatchColumnSelectionIncludeComments.value,
    tableCompletionSchemaQualification: editTableCompletionSchemaQualification.value,
    insertSpaceAfterCompletion: editInsertSpaceAfterCompletion.value,
    sqlServerSpaceConfirmsCompletion: editSqlServerSpaceConfirmsCompletion.value,
    functionCompletionIncludeParams: editFunctionCompletionIncludeParams.value,
    sequenceCompletionEnabled: editSequenceCompletionEnabled.value,
    sortCompletionColumnsAlphabetically: editSortCompletionColumnsAlphabetically.value,
    selectFirstCompletionOnOpen: editSelectFirstCompletionOnOpen.value,
    completionAutoActivationDelayMs: normalizeCompletionAutoActivationDelayDraft(editCompletionAutoActivationDelayMs.value),
    completionTriggerMode: editCompletionTriggerMode.value,
    completionMatchMode: editCompletionMatchMode.value,
    excludedCompletionItems: normalizeExcludedCompletionItems(editExcludedCompletionItems.value),
    wordWrap: editWordWrap.value,
    showWhitespace: editShowWhitespace.value,
    ddlOpenMode: editDdlOpenMode.value,
    vimModeEnabled: editVimModeEnabled.value,
    caretBrowsingEnabled: editCaretBrowsingEnabled.value,
    doubleClickStringSelectionMode: editDoubleClickStringSelectionMode.value,
    autoCloseBrackets: editAutoCloseBrackets.value,
    restoreSqlFromSourcePasteEnabled: editRestoreSqlFromSourcePasteEnabled.value,
    sqlSemanticDiagnosticsMode: editSqlSemanticDiagnosticsMode.value,
    confirmDangerousSqlExecution: editConfirmDangerousSqlExecution.value,
    continueOnErrorOnBatch: editContinueOnErrorOnBatch.value,
    confirmUnsavedSqlClose: editConfirmUnsavedSqlClose.value,
    appCloseUnsavedTabsMode: editAppCloseUnsavedTabsMode.value,
    savedSqlOpenTargetMode: editSavedSqlOpenTargetMode.value,
    aiSqlApplyTargetMode: editAiSqlApplyTargetMode.value,
    welcomePageMode: editWelcomePageMode.value,
    appLayout: editAppLayout.value,
    webLogoPosition: editWebLogoPosition.value,
    tabLayout: editTabLayout.value,
    tabWrapMaxRows: editTabWrapMaxRows.value,
    crossWindowTabDragPreviewEnabled: editCrossWindowTabDragPreviewEnabled.value,
    tabPlacement: editTabPlacement.value,
    colorizeConnectionTabs: editColorizeConnectionTabs.value,
    colorizeConnectionTabsScope: editColorizeConnectionTabsScope.value,
    tabGroupMode: editTabGroupMode.value,
    tabSortMode: editTabSortMode.value,
    tabMaxWidth: editTabMaxWidth.value,
    tabDoubleClickAction: editTabDoubleClickAction.value,
    tabGroupRows: editTabGroupRows.value,
    showColumnCommentsInHeader: editShowColumnCommentsInHeader.value,
    dataGridColumnCommentsInInfoArea: editDataGridColumnCommentsInInfoArea.value,
    showColumnTypesInHeader: editShowColumnTypesInHeader.value,
    showColumnHeaderTooltips: editShowColumnHeaderTooltips.value,
    showResultSourceDatabase: editShowResultSourceDatabase.value,
    resultTabNamingMode: editResultTabNamingMode.value,
    resultTabPreferComments: editResultTabPreferComments.value,
    dataGridShowTransposeFieldMetadata: editDataGridShowTransposeFieldMetadata.value,
    dataGridTransposeMetadataInInfoColumn: editDataGridTransposeMetadataInInfoColumn.value,
    colorizeDataGridCellTypes: editColorizeDataGridCellTypes.value,
    dataGridTypeColorSchemes: editDataGridTypeColorSchemes.value,
    activeDataGridTypeColorSchemeId: editActiveDataGridTypeColorSchemeId.value,
    showIndexIndicatorsInHeader: editShowIndexIndicatorsInHeader.value,
    compactColumnHeaderActions: editCompactColumnHeaderActions.value,
    dataGridQuickEntry: editDataGridQuickEntry.value,
    dataGridFilterEditorView: editDataGridFilterEditorView.value,
    dataGridToolbarLayout: editDataGridToolbarLayout.value,
    dataGridKeepFilterEditorExpanded: editDataGridKeepFilterEditorExpanded.value,
    dataGridOrderByVisible: editDataGridOrderByVisible.value,
    dataGridWhereRatio: editDataGridWhereRatio.value,
    dataGridTextFilterPanelHeight: editDataGridTextFilterPanelHeight.value,
    defaultAutoKeepResults: editDefaultAutoKeepResults.value,
    pinResultTabOnClick: editPinResultTabOnClick.value,
    multiStatementDefaultView: editMultiStatementDefaultView.value,
    defaultExplainView: editDefaultExplainView.value,
    dataGridAutoTransposeSingleRow: editDataGridAutoTransposeSingleRow.value,
    dataGridCellDetailButtonVisible: editDataGridCellDetailButtonVisible.value,
    dataGridCellDetailDialogDefault: editDataGridCellDetailDialogDefault.value,
    dataGridCrosshairHighlight: editDataGridCrosshairHighlight.value,
    dataGridCrosshairRowBg: editDataGridCrosshairRowBg.value,
    dataGridCrosshairColBg: editDataGridCrosshairColBg.value,
    dataGridStripedRows: editDataGridStripedRows.value,
    dataGridZebraRowBg: editDataGridZebraRowBg.value,
    flatteningMultiLineText: editFlatteningMultiLineText.value,
    dataGridShowWhitespace: editDataGridShowWhitespace.value,
    modelGenerationTemplates: editModelGenerationTemplates.value,
    pageSize: editPageSize.value,
    tableOpenPageSize: editTableOpenPageSize.value,
    tableOpenSortMode: editTableOpenSortMode.value,
    tableDatabaseSortDirection: editTableDatabaseSortDirection.value,
    tableLocalSortDirection: editTableLocalSortDirection.value,
    queryResultMaxRowsEnabled: editQueryResultMaxRowsEnabled.value,
    queryResultMaxRows: editQueryResultMaxRows.value,
    externalSqlEditorMaxMb: editExternalSqlEditorMaxMb.value,
    infiniteScroll: editInfiniteScroll.value,
    regexMaxMatchCount: editRegexMaxMatchCount.value,
    autoCalculateTotalRows: editAutoCalculateTotalRows.value,
    tableColumnTemplateFields: normalizedEditTableColumnTemplateFields.value,
    shortcuts: editShortcuts.value,
    sqlFormatter: normalizeSqlFormatterSettings(editSqlFormatter.value),
    sidebarActivation: editSidebarActivation.value,
    sidebarColumnDoubleClickAction: editSidebarColumnDoubleClickAction.value,
    sidebarObjectDisplay: editSidebarObjectDisplay.value,
    sidebarSimpleHideIndexes: editSidebarSimpleHideIndexes.value,
    routineSourceOpenMode: editRoutineSourceOpenMode.value,
    sidebarTableSearchEnabled: editSidebarTableSearchEnabled.value,
    sidebarSearchOpenedDatabasesOnly: editSidebarSearchOpenedDatabasesOnly.value,
    autoSelectActiveSidebarNode: editAutoSelectActiveSidebarNode.value,
    sidebarPinDefaultDatabase: editSidebarPinDefaultDatabase.value,
    sidebarBrowseObjectsOnDatabaseActivation: editSidebarBrowseObjectsOnDatabaseActivation.value,
    sidebarAutoExpandOnDatabaseActivation: editSidebarAutoExpandOnDatabaseActivation.value,
    sidebarTableClickNavigation: editSidebarTableClickNavigation.value,
    openTabsRestoreMode: editOpenTabsRestoreMode.value,
    autoReloadRestoredDataTabsOnOpen: editAutoReloadRestoredDataTabsOnOpen.value,
    disconnectTabHandlingMode: editDisconnectTabHandlingMode.value,
    deleteConnectionTabHandlingMode: editDeleteConnectionTabHandlingMode.value,
    rememberConnectionDatabaseOnDelete: editRememberConnectionDatabaseOnDelete.value,
    deepLinkConnectionConfirmMode: editDeepLinkConnectionConfirmMode.value,
    duplicateTabTitleMode: editDuplicateTabTitleMode.value,
    dataTabReuseMode: editDataTabReuseMode.value,
    openDataTabsNextToActive: editOpenDataTabsNextToActive.value,
    openTablesInDetachedWindow: editOpenTablesInDetachedWindow.value,
    prefillNewQueryWithSelect: editPrefillNewQueryWithSelect.value,
    openQueryOnConnectionOpen: editOpenQueryOnConnectionOpen.value,
    generateSqlIncludeDatabaseName: editGenerateSqlIncludeDatabaseName.value,
    generateSqlQuoteIdentifiers: editGenerateSqlQuoteIdentifiers.value,
    formatSqlOnSqlFileSave: editFormatSqlOnSqlFileSave.value,
    showTableDdlHoverPreview: editShowTableDdlHoverPreview.value,
    tableHoverLookupMode: editTableHoverLookupMode.value,
    updateNotificationsEnabled: editAutoUpdateApp.value,
    autoDownloadUpdates: editAutoUpdateApp.value,
    autoUpdateApp: editAutoUpdateApp.value,
    autoUpdateDrivers: editAutoUpdateDrivers.value,
    autoUpdateJdbc: editAutoUpdateJdbc.value,
    autoUpdateMcp: editAutoUpdateMcp.value,
    autoUpdatePlugins: editAutoUpdatePlugins.value,
    sidebarObjectInfoMode: editSidebarObjectInfoMode.value,
    sidebarAllowHorizontalScroll: editSidebarAllowHorizontalScroll.value,
    sidebarShowConnectionEndpoints: editSidebarShowConnectionEndpoints.value,
    sidebarHoverEnabled: editSidebarHoverEnabled.value,
    sidebarHoverDelay: editSidebarHoverDelay.value,
    sidebarShowTooltips: editSidebarShowTooltips.value,
    sidebarIndent: editSidebarIndent.value,
    sidebarFontSize: editSidebarFontSize.value,
    sidebarDensity: editSidebarDensity.value,
    sidebarConnectionIconStyle: editSidebarConnectionIconStyle.value,
    sidebarHiddenTablePrefixes: normalizeSidebarHiddenTablePrefixes(editSidebarHiddenTablePrefixes.value),
    sidebarCopyTableNameSeparator: editSidebarCopyTableNameSeparator.value,
    sidebarCopyTableNameIncludeSchema: editSidebarCopyTableNameIncludeSchema.value,
    redisKeyTemplates: normalizeRedisKeyTemplates(editRedisKeyTemplates.value),
    redisDatabaseDisplayLimit: editRedisDatabaseDisplayLimit.value,
    exportBatchSize: editExportBatchSize.value,
    preferredExportPath: editPreferredExportPath.value,
    damengClientBinDir: editDamengClientBinDir.value,
    autoOpenExportFolder: editAutoOpenExportFolder.value,
    applyColumnFormattersOnExport: editApplyColumnFormattersOnExport.value,
    csvWithoutBom: editCsvWithoutBom.value,
    csvQuoteMode: editCsvQuoteMode.value,
    csvNullMode: editCsvNullMode.value,
    queryResultExportFileNameSource: editQueryResultExportFileNameSource.value,
    globalNumberGrouping: editGlobalNumberGrouping.value,
    globalDateTimeDisplayFormat: editGlobalDateTimeDisplayFormat.value,
    globalDateTimeExportFormat: editGlobalDateTimeExportFormat.value,
    globalDateTimeImportFormat: editGlobalDateTimeImportFormat.value,
    exportRowLimitEnabled: editExportRowLimitEnabled.value,
    exportRowLimit: editExportRowLimit.value,
    queryExportKeysetOptimizationEnabled: editQueryExportKeysetOptimizationEnabled.value,
    updateDownloadSource: editUpdateDownloadSource.value,
    updateChannel: editUpdateChannel.value,
    toolbarItems: { ...editToolbarItems.value },
    toolbarItemOrder: [...editToolbarItemOrder.value],
    snippets: editSnippets.value,
    snippetTriggerKey: editSnippetTriggerKey.value,
    sqlShortcuts: editSqlShortcuts.value,
    sqlVariableSubstitutionEnabled: editSqlVariableSubstitutionEnabled.value,
    sqlVariableSyntaxOverrides: editSqlVariableSyntaxOverrides.value,
    clickTableNavigationTarget: editClickTableNavigationTarget.value,
    objectBrowserAutoOpenDetailPanel: editObjectBrowserAutoOpenDetailPanel.value,
  };
}

const editEditorSettingsBase = ref<EditorSettingsDraft>(editorSettingsDraftFromSettings(settingsStore.editorSettings));
const hasEditorDraftChanges = computed(() => editorSettingsDraftChanged(currentEditorSettingsDraft(), editEditorSettingsBase.value));

// Defaults can also be changed from the result-grid menu while this dialog is
// open. Refresh untouched draft fields so both entry points stay consistent,
// without overwriting an edit the user is actively making here.
watch(
  () => [settingsStore.editorSettings.pageSize, settingsStore.editorSettings.tableOpenPageSize] as const,
  ([pageSize, tableOpenPageSize]) => {
    if (editPageSize.value === editEditorSettingsBase.value.pageSize) {
      editPageSize.value = pageSize;
      editEditorSettingsBase.value.pageSize = pageSize;
    }
    if (editTableOpenPageSize.value === editEditorSettingsBase.value.tableOpenPageSize) {
      editTableOpenPageSize.value = tableOpenPageSize;
      editEditorSettingsBase.value.tableOpenPageSize = tableOpenPageSize;
    }
  },
);

// --- Background image draft state ---
function cloneBackgroundImageDraft(settings: BackgroundImageSettings): BackgroundImageSettings {
  return JSON.parse(JSON.stringify(settings)) as BackgroundImageSettings;
}

async function checkBackgroundImageFileExists() {
  const filePath = editBackgroundImage.value.filePath;
  if (!filePath) {
    backgroundImageFileMissing.value = false;
    return;
  }
  try {
    backgroundImageFileMissing.value = !(await checkBackgroundImage(filePath));
  } catch {
    backgroundImageFileMissing.value = true;
  }
}

async function pickBackgroundImage() {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({
      multiple: false,
      filters: [{ name: t("settings.backgroundImageFilterName"), extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif"] }],
    });
    if (Array.isArray(selected) || typeof selected !== "string" || !selected) return;
    try {
      const { stat } = await import("@tauri-apps/plugin-fs");
      const metadata = await stat(selected);
      if (metadata.size > BACKGROUND_IMAGE_STORAGE_LIMIT_BYTES) {
        toast(t("settings.backgroundImageTooLarge"), 4000);
        return;
      }
    } catch {
      // The Rust command re-validates; keep going so it can produce the error.
    }
    const info = await saveBackgroundImage(selected);
    editBackgroundImage.value = {
      ...defaultBackgroundImageSettings(),
      opacity: editBackgroundImage.value.opacity,
      blur: editBackgroundImage.value.blur,
      displayMode: editBackgroundImage.value.displayMode,
      filePath: info.storedPath,
      fileName: info.fileName,
    };
    backgroundImageFileMissing.value = false;
  } catch (error) {
    // Surface every failure (missing command in a stale binary, fs scope, copy
    // errors): Tauri rejections are plain strings, so String() keeps the detail.
    console.error("[dbx] background image selection failed", error);
    toast(`${t("settings.backgroundImageSaveFailed")}: ${error instanceof Error ? error.message : String(error)}`, 6000);
  }
}

function clearBackgroundImageDraft() {
  const previousPath = editBackgroundImage.value.filePath;
  editBackgroundImage.value = {
    ...defaultBackgroundImageSettings(),
    opacity: editBackgroundImage.value.opacity,
    blur: editBackgroundImage.value.blur,
    displayMode: editBackgroundImage.value.displayMode,
  };
  backgroundImageFileMissing.value = false;
  if (previousPath) pendingBackgroundImageCleanup = previousPath;
}

function updateBackgroundImageDisplayMode(mode: unknown) {
  editBackgroundImage.value = { ...editBackgroundImage.value, displayMode: normalizeBackgroundImageDisplayMode(mode) };
}

// Slider shows surface transparency (100% = wallpaper most visible); the stored
// field stays surface opacity, so the value is inverted on the way in/out.
function updateBackgroundImageTransparency(transparencyPercent: number) {
  editBackgroundImage.value = { ...editBackgroundImage.value, opacity: Math.min(1, Math.max(0.05, 1 - transparencyPercent / 100)) };
}

function updateBackgroundImageBlur(value: number) {
  editBackgroundImage.value = { ...editBackgroundImage.value, blur: Math.min(20, Math.max(0, Math.round(value))) };
}

const snippetDialogOpen = ref(false);
const snippetEditingId = ref<string | null>(null);
const snippetForm = ref({ label: "", prefix: "", body: "" });
const snippetFormPrefixError = ref("");

const sqlShortcutDialogOpen = ref(false);
const sqlShortcutEditingId = ref<string | null>(null);
const sqlShortcutForm = ref<SqlShortcutFormState>(emptySqlShortcutForm());
const sqlShortcutFormLabelError = ref("");
const sqlShortcutPreviewDatabaseType = ref<DatabaseType>("mysql");
const sqlShortcutDatabaseTypesOpen = ref(false);
const editingSqlShortcutInputId = ref<string | null>(null);
const iconThemeBlackDescriptionText = computed(() => (isMacOS() ? t("settings.iconThemeBlackDescriptionMac") : t("settings.iconThemeBlackDescription")));
const layoutDescTruncated = {
  separated: ref<boolean>(false),
  classic: ref<boolean>(false),
};
const layoutDescRefs = {
  separated: ref<HTMLElement | null>(null),
  classic: ref<HTMLElement | null>(null),
};
let layoutDescObservers: Record<InterfaceLayout, ResizeObserver | undefined> = {
  separated: undefined,
  classic: undefined,
};
function observeElementTruncation(el: Ref<HTMLElement | null>, truncated: Ref<boolean>) {
  if (!el.value) return;

  const observer = new ResizeObserver(() => {
    truncated.value = checkElementTruncation(el.value);
  });

  observer.observe(el.value);
  return observer;
}

function initTruncationObservers() {
  layoutDescObservers.separated = observeElementTruncation(layoutDescRefs.separated, layoutDescTruncated.separated);
  layoutDescObservers.classic = observeElementTruncation(layoutDescRefs.classic, layoutDescTruncated.classic);
}

function cleanupTruncationObservers() {
  layoutDescObservers.separated?.disconnect();
  layoutDescObservers.classic?.disconnect();
}

function setLayoutDescRef(layout: InterfaceLayout, el: unknown) {
  layoutDescRefs[layout].value = el instanceof HTMLElement ? el : null;
}

function checkLayoutDescTruncation() {
  checkTruncationForRefs([
    { el: layoutDescRefs.separated, truncated: layoutDescTruncated.separated },
    { el: layoutDescRefs.classic, truncated: layoutDescTruncated.classic },
  ]);
}

function checkTruncationForRefs(items: Array<{ el: Ref<HTMLElement | null>; truncated: Ref<boolean> }>) {
  nextTick(() => {
    for (const item of items) {
      if (item.el.value) {
        item.truncated.value = checkElementTruncation(item.el.value);
      }
    }
  });
}

function checkElementTruncation(el: HTMLElement | null) {
  return el ? el.scrollWidth > el.clientWidth : false;
}

function openAddSnippetDialog() {
  snippetEditingId.value = null;
  snippetForm.value = { label: "", prefix: "", body: "" };
  snippetFormPrefixError.value = "";
  snippetDialogOpen.value = true;
}

function openEditSnippetDialog(snippet: SqlSnippet) {
  snippetEditingId.value = snippet.id;
  snippetForm.value = {
    label: snippet.label,
    prefix: snippet.prefix,
    body: snippet.body,
  };
  snippetFormPrefixError.value = "";
  snippetDialogOpen.value = true;
}

function saveSnippet() {
  const prefix = snippetForm.value.prefix.trim();
  if (!prefix) {
    snippetFormPrefixError.value = "Prefix is required.";
    return;
  }
  const duplicate = editSnippets.value.find((s) => s.prefix === prefix && s.id !== snippetEditingId.value);
  if (duplicate) {
    snippetFormPrefixError.value = "Prefix must be unique.";
    return;
  }
  if (snippetEditingId.value) {
    const idx = editSnippets.value.findIndex((s) => s.id === snippetEditingId.value);
    if (idx !== -1) {
      editSnippets.value[idx] = {
        id: snippetEditingId.value,
        label: snippetForm.value.label.trim() || prefix,
        prefix,
        body: snippetForm.value.body,
        enabled: editSnippets.value[idx].enabled !== false,
      };
    }
  } else {
    editSnippets.value.push({
      id: uuid(),
      label: snippetForm.value.label.trim() || prefix,
      prefix,
      body: snippetForm.value.body,
      enabled: true,
    });
  }
  snippetDialogOpen.value = false;
}

function setSnippetEnabled(id: string, enabled: boolean) {
  const idx = editSnippets.value.findIndex((s) => s.id === id);
  if (idx === -1) return;
  editSnippets.value[idx] = { ...editSnippets.value[idx], enabled };
}

function deleteSnippet(id: string) {
  editSnippets.value = editSnippets.value.filter((s) => s.id !== id);
  selectedSnippetIds.value.delete(id);
}

function confirmDeleteSnippet(snippet: SqlSnippet) {
  if (window.confirm(`Delete snippet "${snippet.label}"?`)) {
    deleteSnippet(snippet.id);
  }
}
// --- Snippet import (VS Code snippets JSON) ---

const snippetsImporting = ref(false);
const snippetsFileInputRef = ref<HTMLInputElement | null>(null);

function onImportSnippetsClick() {
  if (snippetsImporting.value) return;
  if (isTauriRuntime()) {
    void importSnippetsFromDesktop();
    return;
  }
  snippetsFileInputRef.value?.click();
}

async function importSnippetsFromDesktop() {
  snippetsImporting.value = true;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({
      multiple: false,
      filters: [{ name: "VS Code Snippets", extensions: ["json", "code-snippets"] }],
    });
    if (typeof selected !== "string") return;
    const { open: openFile } = await import("@tauri-apps/plugin-fs");
    const file = await openFile(selected, { read: true });
    try {
      applyImportedSnippets(await readVscodeSnippetsFile(file));
    } finally {
      await file.close();
    }
  } catch (error) {
    toast(t("settings.snippetsImportReadFailed", { message: error instanceof Error ? error.message : String(error) }), 5000);
  } finally {
    snippetsImporting.value = false;
  }
}

async function handleSnippetsFileInputChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  // Reject oversized files before reading them into memory.
  if (file.size > MAX_VSCODE_SNIPPETS_IMPORT_FILE_BYTES) {
    toast(translateSnippetsImportError({ code: "too-large" }), 5000);
    return;
  }
  snippetsImporting.value = true;
  try {
    applyImportedSnippets(parseVscodeSnippetsFile(await file.text()));
  } catch (error) {
    toast(t("settings.snippetsImportReadFailed", { message: error instanceof Error ? error.message : String(error) }), 5000);
  } finally {
    snippetsImporting.value = false;
  }
}

// Import only updates the draft; the snippets tab is Apply-based, so the dirty
// check and Apply footer pick the change up without touching the store here.
function applyImportedSnippets(result: VscodeSnippetsParseResult) {
  if (!result.ok) {
    toast(translateSnippetsImportError(result.error), 5000);
    return;
  }
  const merged = mergeImportedVscodeSnippets(editSnippets.value, result.value);
  editSnippets.value = merged.snippets;
  toast(merged.renamedCount > 0 ? t("settings.snippetsImportSuccessRenamed", { count: merged.importedCount, renamed: merged.renamedCount }) : t("settings.snippetsImportSuccess", { count: merged.importedCount }), 2500);
}

function translateSnippetsImportError(error: VscodeSnippetsImportError): string {
  switch (error.code) {
    case "too-large":
      return t("settings.snippetsImportFileTooLarge", { limit: `${MAX_VSCODE_SNIPPETS_IMPORT_FILE_BYTES / (1024 * 1024)} MB` });
    case "invalid-json":
      return t("settings.snippetsImportInvalidJson");
    case "invalid-structure":
      return t("settings.snippetsImportInvalidStructure");
    case "no-valid-snippets":
      return t("settings.snippetsImportNoValidSnippets");
  }
}

// --- Snippet export (VS Code snippets JSON) ---

const snippetsExporting = ref(false);

function onExportSnippetsClick() {
  if (snippetsExporting.value || editSnippets.value.length === 0) return;
  if (isTauriRuntime()) {
    void exportSnippetsToDesktop();
    return;
  }
  exportSnippetsToBrowser();
}

async function exportSnippetsToDesktop() {
  snippetsExporting.value = true;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const target = await save({
      defaultPath: "dbx-snippets.json",
      filters: [{ name: "VS Code Snippets", extensions: ["json", "code-snippets"] }],
    });
    if (typeof target !== "string") return;
    const { writeTextFile } = await import("@tauri-apps/plugin-fs");
    await writeTextFile(target, serializeVscodeSnippetsFile(editSnippets.value));
    toast(t("settings.snippetsExportSuccess", { count: editSnippets.value.length }), 2500);
  } catch (error) {
    toast(t("settings.snippetsExportWriteFailed", { message: error instanceof Error ? error.message : String(error) }), 5000);
  } finally {
    snippetsExporting.value = false;
  }
}

function exportSnippetsToBrowser() {
  try {
    const blob = new Blob([serializeVscodeSnippetsFile(editSnippets.value)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "dbx-snippets.json";
    anchor.click();
    URL.revokeObjectURL(url);
    toast(t("settings.snippetsExportSuccess", { count: editSnippets.value.length }), 2500);
  } catch (error) {
    toast(t("settings.snippetsExportWriteFailed", { message: error instanceof Error ? error.message : String(error) }), 5000);
  }
}

function openAddSqlShortcutDialog() {
  sqlShortcutEditingId.value = null;
  sqlShortcutForm.value = emptySqlShortcutForm();
  sqlShortcutFormLabelError.value = "";
  sqlShortcutPreviewDatabaseType.value = "mysql";
  sqlShortcutDatabaseTypesOpen.value = false;
  editingSqlShortcutInputId.value = null;
  sqlShortcutDialogOpen.value = true;
}

function openEditSqlShortcutDialog(action: SqlShortcutAction) {
  sqlShortcutEditingId.value = action.id;
  const databaseTypes = action.databaseTypes ? [...action.databaseTypes] : [];
  const sqlByDatabaseType = action.sqlByDatabaseType ? { ...action.sqlByDatabaseType } : {};
  const editingDatabaseType = databaseTypes[0] ?? "";
  const fallbackSql = action.sql;
  sqlShortcutForm.value = {
    label: action.label,
    shortcut: action.shortcut,
    sql: fallbackSql,
    body: editingDatabaseType ? resolveSqlShortcutBody(action, editingDatabaseType) : fallbackSql,
    kind: action.kind === "select-limit" || action.id === BUILTIN_SQL_SHORTCUT_SELECT_LIMIT_ID ? "select-limit" : "template",
    limit: normalizeSqlShortcutLimit(action.limit),
    databaseTypes,
    sqlByDatabaseType,
    editingDatabaseType,
  };
  sqlShortcutFormLabelError.value = "";
  sqlShortcutPreviewDatabaseType.value = databaseTypes[0] ?? "mysql";
  sqlShortcutDatabaseTypesOpen.value = false;
  editingSqlShortcutInputId.value = null;
  sqlShortcutDialogOpen.value = true;
}

const sqlShortcutFormIsBuiltin = computed(() => !!sqlShortcutEditingId.value && isBuiltinSqlShortcut(sqlShortcutEditingId.value));

const sqlShortcutFormBuiltinLabel = computed(() => {
  if (!sqlShortcutEditingId.value) return "";
  return sqlShortcutDisplayLabel({
    id: sqlShortcutEditingId.value,
    label: sqlShortcutForm.value.label,
    shortcut: "",
    sql: "",
  });
});

function sqlShortcutDisplayLabel(action: SqlShortcutAction): string {
  if (action.id === BUILTIN_SQL_SHORTCUT_SELECT_LIMIT_ID) return t("settings.sqlShortcutBuiltinSelectLimit");
  if (action.id === BUILTIN_SQL_SHORTCUT_COUNT_ID) return t("settings.sqlShortcutBuiltinCount");
  return action.label;
}

function onSqlShortcutEditingDatabaseTypeChange(next: DatabaseType | "") {
  if (!next) return;
  patchSqlShortcutFormBodies(switchSqlShortcutEditingDatabaseType(sqlShortcutFormBodies(sqlShortcutForm.value), next));
}

function toggleSqlShortcutDatabaseType(dbType: DatabaseType) {
  patchSqlShortcutFormBodies(toggleSqlShortcutFormDatabaseType(sqlShortcutFormBodies(sqlShortcutForm.value), dbType));
}

function clearSqlShortcutDatabaseTypes() {
  patchSqlShortcutFormBodies(clearSqlShortcutFormBodies(sqlShortcutFormBodies(sqlShortcutForm.value)));
}

function applySqlShortcutSqlToAllSelected() {
  patchSqlShortcutFormBodies(applySqlShortcutBodyToAllSelected(sqlShortcutFormBodies(sqlShortcutForm.value)));
  toast(t("settings.sqlShortcutsApplySqlToAllSelectedDone"), 2500);
}

const sqlShortcutFormPreviewSql = computed(() =>
  sqlShortcutDisplaySql(
    {
      id: sqlShortcutEditingId.value ?? "preview",
      label: "preview",
      shortcut: "",
      sql: sqlShortcutForm.value.sql,
      kind: sqlShortcutForm.value.kind,
      limit: sqlShortcutForm.value.limit,
      sqlByDatabaseType: sqlShortcutForm.value.sqlByDatabaseType,
    },
    sqlShortcutForm.value.kind === "select-limit" ? sqlShortcutPreviewDatabaseType.value : sqlShortcutForm.value.editingDatabaseType || undefined,
  ),
);

function sqlShortcutListSql(action: SqlShortcutAction): string {
  return sqlShortcutDisplaySql(action);
}

function sqlShortcutDatabaseTypesLabel(action: SqlShortcutAction): string {
  if (isBuiltinSqlShortcut(action.id) || !action.databaseTypes?.length) return t("settings.sqlShortcutsDatabaseTypesAll");
  return action.databaseTypes.map((dbType) => dbTypeLabel(dbType)).join(", ");
}

function saveSqlShortcut() {
  const editingId = sqlShortcutEditingId.value;
  const existing = editingId ? editSqlShortcuts.value.find((item) => item.id === editingId) : undefined;
  const isBuiltin = !!editingId && isBuiltinSqlShortcut(editingId);

  if (isBuiltin && existing) {
    const limit = normalizeSqlShortcutLimit(sqlShortcutForm.value.limit);
    const payload: SqlShortcutAction = {
      ...existing,
      shortcut: sqlShortcutForm.value.shortcut.trim(),
      enabled: existing.enabled !== false,
    };
    if (existing.id === BUILTIN_SQL_SHORTCUT_SELECT_LIMIT_ID || existing.kind === "select-limit") {
      payload.kind = "select-limit";
      payload.limit = limit;
      payload.sql = canonicalSqlShortcutSql({ kind: "select-limit", limit, sql: "" });
      delete payload.databaseTypes;
      delete payload.sqlByDatabaseType;
    }
    const nextShortcuts = editSqlShortcuts.value.map((item) => (item.id === editingId ? payload : item));
    if (sqlShortcutsHaveConflicts(nextShortcuts, editShortcuts.value)) {
      toast(t("settings.shortcutConflict"), 3000);
      return;
    }
    editSqlShortcuts.value = nextShortcuts.map(editableSqlShortcut);
    sqlShortcutDialogOpen.value = false;
    void commitSqlShortcuts();
    return;
  }

  const label = sqlShortcutForm.value.label.trim();
  if (!label) {
    sqlShortcutFormLabelError.value = t("settings.sqlShortcutsLabelRequired");
    return;
  }
  const bodies = buildSqlShortcutBodiesForSave(sqlShortcutFormBodies(sqlShortcutForm.value));
  const payload: SqlShortcutAction = {
    id: editingId ?? uuid(),
    label,
    shortcut: sqlShortcutForm.value.shortcut.trim(),
    sql: bodies.sql,
    enabled: existing?.enabled !== false,
  };
  if (bodies.databaseTypes) payload.databaseTypes = bodies.databaseTypes;
  if (bodies.sqlByDatabaseType) payload.sqlByDatabaseType = bodies.sqlByDatabaseType;
  const nextShortcuts = editingId ? editSqlShortcuts.value.map((item) => (item.id === editingId ? payload : item)) : [...editSqlShortcuts.value, payload];
  if (sqlShortcutsHaveConflicts(nextShortcuts, editShortcuts.value)) {
    toast(t("settings.shortcutConflict"), 3000);
    return;
  }
  editSqlShortcuts.value = nextShortcuts.map(editableSqlShortcut);
  sqlShortcutDialogOpen.value = false;
  void commitSqlShortcuts();
}

function confirmDeleteSqlShortcut(action: SqlShortcutAction) {
  if (isBuiltinSqlShortcut(action.id)) {
    toast(t("settings.sqlShortcutsBuiltinDeleteBlocked"), 3000);
    return;
  }
  if (window.confirm(t("settings.sqlShortcutsDeleteConfirm", { name: sqlShortcutDisplayLabel(action) }))) {
    deleteSqlShortcut(action.id);
  }
}

function setSqlShortcutEnabled(id: string, enabled: boolean) {
  const idx = editSqlShortcuts.value.findIndex((item) => item.id === id);
  if (idx === -1) return;
  if (enabled) {
    const next = editSqlShortcuts.value.map((item) => (item.id === id ? { ...item, enabled } : item));
    if (sqlShortcutsHaveConflicts(next, editShortcuts.value)) {
      toast(t("settings.shortcutConflict"), 3000);
      return;
    }
  }
  editSqlShortcuts.value[idx] = { ...editSqlShortcuts.value[idx], enabled };
  void commitSqlShortcuts();
}

function deleteSqlShortcut(id: string) {
  if (isBuiltinSqlShortcut(id)) return;
  editSqlShortcuts.value = editSqlShortcuts.value.filter((item) => item.id !== id);
  void commitSqlShortcuts();
}

function onSqlShortcutBindingKeydown(id: string, event: KeyboardEvent) {
  event.preventDefault();
  event.stopPropagation();
  if (editingSqlShortcutInputId.value !== id) return;
  if (event.key === "Escape") {
    editingSqlShortcutInputId.value = null;
    return;
  }
  const shortcut = eventToShortcut(event);
  if (!shortcut) return;
  // macOS 上 ⌘H/⌥⌘H 属于系统 Hide 快捷键（见 MACOS_RESERVED_SHORTCUTS），
  // 若允许记录并持久化，配置层仍会 preventDefault 并重新劫持它们，因此输入时直接拒绝。
  if (isReservedShortcut(shortcut)) {
    toast(t("settings.shortcutReserved"), 3000);
    editingSqlShortcutInputId.value = null;
    return;
  }
  sqlShortcutForm.value = { ...sqlShortcutForm.value, shortcut };
  editingSqlShortcutInputId.value = null;
}

function focusSqlShortcutInput(id: string) {
  editingSqlShortcutInputId.value = id;
  const input = document.querySelector<HTMLInputElement>(`[data-sql-shortcut-input="${id}"]`);
  requestAnimationFrame(() => {
    input?.focus();
    input?.select();
  });
}

function cancelSqlShortcutInputEdit() {
  editingSqlShortcutInputId.value = null;
}

function clearSqlShortcutBinding() {
  sqlShortcutForm.value = { ...sqlShortcutForm.value, shortcut: "" };
}

async function commitSqlShortcuts() {
  const sqlShortcuts = editSqlShortcuts.value.map(editableSqlShortcut);
  try {
    await settingsStore.updateEditorSettingsAndPersist({ sqlShortcuts });
    editEditorSettingsBase.value = {
      ...editEditorSettingsBase.value,
      sqlShortcuts: JSON.parse(JSON.stringify(sqlShortcuts)) as SqlShortcutAction[],
    };
  } catch (error) {
    applySettingsErrorToast(error);
  }
}

const uiFontPreviewValues = new Set([DEFAULT_UI_FONT_FAMILY, SYSTEM_UI_FONT_FAMILY]);

const systemFontOptions = computed(() => {
  return buildFontFamilyOptions(systemFonts.value, [editFontFamily.value]);
});

const tableFontOptions = computed(() => buildFontFamilyOptions(systemFonts.value, [editTableFontFamily.value], [DEFAULT_DATA_GRID_FONT_FAMILY]));

const uiFontOptions = computed(() => {
  const options = new Set([SYSTEM_UI_FONT_FAMILY, DEFAULT_UI_FONT_FAMILY, ...systemFontOptions.value]);
  if (editUiFontFamily.value) options.add(editUiFontFamily.value);
  return [...options];
});

function displayUiFontFamily(value: string): string {
  if (value === SYSTEM_UI_FONT_FAMILY) return t("settings.uiFontSystemDefault");
  if (value === DEFAULT_UI_FONT_FAMILY) return t("settings.uiFontAppDefault");
  return displayFontFamily(value);
}

function fontOptionStyle(value: string, selectedValue = editFontFamily.value) {
  return isPresetFontFamily(value) || uiFontPreviewValues.has(value) || value === selectedValue ? { fontFamily: value } : undefined;
}

async function loadSystemFontOptions() {
  if (systemFontsLoaded.value || systemFontsLoading.value) return;
  systemFontsLoading.value = true;
  try {
    systemFonts.value = await loadSystemFontNames();
    systemFontsLoaded.value = true;
  } catch {
    systemFonts.value = [];
  } finally {
    systemFontsLoading.value = false;
  }
}

// An import always leaves the loaded draft pending an explicit Apply, even
// when every imported value happens to equal the saved settings — without this
// the footer Apply / Apply & Close buttons stay disabled right after "载入设置"
// and the "请应用以保存" toast points at a disabled button.
// Declared before syncEditorSettingsDraftFromStore because the immediate
// settingsVisible watch calls it during setup (a later declaration would be
// hit in its temporal dead zone and crash the settings page on open).
const hasImportedSettingsPendingApply = ref(false);

function syncEditorSettingsDraftFromStore() {
  editFontFamily.value = settingsStore.editorSettings.fontFamily;
  editFontSize.value = settingsStore.editorSettings.fontSize;
  editAiFontFamily.value = settingsStore.editorSettings.aiFontFamily;
  editAiFontSize.value = settingsStore.editorSettings.aiFontSize;
  editTableFontFamily.value = settingsStore.editorSettings.tableFontFamily;
  editUiFontFamily.value = settingsStore.editorSettings.uiFontFamily;
  editUiScale.value = settingsStore.editorSettings.uiScale;
  editFontSmoothing.value = settingsStore.editorSettings.fontSmoothing;
  editTheme.value = settingsStore.editorSettings.theme;
  editBackgroundImage.value = cloneBackgroundImageDraft(settingsStore.editorSettings.backgroundImage);
  pendingBackgroundImageCleanup = null;
  editCustomThemes.value = [...(settingsStore.editorSettings.customThemes.length > 0 ? settingsStore.editorSettings.customThemes : DEFAULT_CUSTOM_THEMES)];
  editActiveCustomThemeId.value = settingsStore.editorSettings.activeCustomThemeId || editCustomThemes.value[0]?.id || "default";
  editExecuteMode.value = settingsStore.editorSettings.executeMode;
  editDefaultTransactionMode.value = settingsStore.editorSettings.defaultTransactionMode;
  editKeepExplicitTransactionInAutoCommit.value = settingsStore.editorSettings.keepExplicitTransactionInAutoCommit;
  editGlobalConnectTimeoutSecs.value = settingsStore.editorSettings.globalConnectTimeoutSecs;
  editGlobalQueryTimeoutSecs.value = settingsStore.editorSettings.globalQueryTimeoutSecs;
  editExecuteAllOnBlankLine.value = settingsStore.editorSettings.executeAllOnBlankLine;
  editShowExecutionTargetPicker.value = settingsStore.editorSettings.showExecutionTargetPicker;
  editShowStatementRunButtons.value = settingsStore.editorSettings.showStatementRunButtons;
  editLocateCursorOnGutterExecute.value = settingsStore.editorSettings.locateCursorOnGutterExecute;
  editShowLineNumbers.value = settingsStore.editorSettings.showLineNumbers;
  editShowCurrentStatementFrame.value = settingsStore.editorSettings.showCurrentStatementFrame;
  editShowInsertValueHints.value = settingsStore.editorSettings.showInsertValueHints;
  editShowConnectionGroupPath.value = settingsStore.editorSettings.showConnectionGroupPath;
  editAutoAliasTables.value = settingsStore.editorSettings.autoAliasTables;
  editQualifyColumnCompletions.value = settingsStore.editorSettings.qualifyColumnCompletions;
  editBatchColumnSelectionIncludeComments.value = settingsStore.editorSettings.batchColumnSelectionIncludeComments;
  editTableCompletionSchemaQualification.value = settingsStore.editorSettings.tableCompletionSchemaQualification;
  editInsertSpaceAfterCompletion.value = settingsStore.editorSettings.insertSpaceAfterCompletion;
  editSqlServerSpaceConfirmsCompletion.value = settingsStore.editorSettings.sqlServerSpaceConfirmsCompletion;
  editFunctionCompletionIncludeParams.value = settingsStore.editorSettings.functionCompletionIncludeParams;
  editSequenceCompletionEnabled.value = settingsStore.editorSettings.sequenceCompletionEnabled;
  editSortCompletionColumnsAlphabetically.value = settingsStore.editorSettings.sortCompletionColumnsAlphabetically;
  editSelectFirstCompletionOnOpen.value = settingsStore.editorSettings.selectFirstCompletionOnOpen;
  editCompletionAutoActivationDelayMs.value = settingsStore.editorSettings.completionAutoActivationDelayMs;
  editCompletionTriggerMode.value = settingsStore.editorSettings.completionTriggerMode;
  editCompletionMatchMode.value = settingsStore.editorSettings.completionMatchMode;
  editExcludedCompletionItems.value = settingsStore.editorSettings.excludedCompletionItems.join("\n");
  editWordWrap.value = settingsStore.editorSettings.wordWrap;
  editShowWhitespace.value = settingsStore.editorSettings.showWhitespace;
  editDdlOpenMode.value = settingsStore.editorSettings.ddlOpenMode;
  editVimModeEnabled.value = settingsStore.editorSettings.vimModeEnabled;
  editCaretBrowsingEnabled.value = settingsStore.editorSettings.caretBrowsingEnabled;
  editDoubleClickStringSelectionMode.value = settingsStore.editorSettings.doubleClickStringSelectionMode;
  editAutoCloseBrackets.value = settingsStore.editorSettings.autoCloseBrackets;
  editRestoreSqlFromSourcePasteEnabled.value = settingsStore.editorSettings.restoreSqlFromSourcePasteEnabled;
  editSqlSemanticDiagnosticsMode.value = settingsStore.editorSettings.sqlSemanticDiagnosticsMode;
  editSqlSemanticDiagnosticsEnabled.value = settingsStore.editorSettings.sqlSemanticDiagnosticsEnabled;
  editConfirmDangerousSqlExecution.value = settingsStore.editorSettings.confirmDangerousSqlExecution;
  editContinueOnErrorOnBatch.value = settingsStore.editorSettings.continueOnErrorOnBatch;
  editConfirmUnsavedSqlClose.value = settingsStore.editorSettings.confirmUnsavedSqlClose;
  editAppCloseUnsavedTabsMode.value = settingsStore.editorSettings.appCloseUnsavedTabsMode;
  editSavedSqlOpenTargetMode.value = settingsStore.editorSettings.savedSqlOpenTargetMode;
  editAiSqlApplyTargetMode.value = settingsStore.editorSettings.aiSqlApplyTargetMode;
  editWelcomePageMode.value = settingsStore.editorSettings.welcomePageMode;
  editAppLayout.value = settingsStore.editorSettings.appLayout;
  editWebLogoPosition.value = settingsStore.editorSettings.webLogoPosition;
  editTabLayout.value = settingsStore.editorSettings.tabLayout;
  editTabWrapMaxRows.value = settingsStore.editorSettings.tabWrapMaxRows;
  editCrossWindowTabDragPreviewEnabled.value = settingsStore.editorSettings.crossWindowTabDragPreviewEnabled;
  editTabPlacement.value = settingsStore.editorSettings.tabPlacement;
  editColorizeConnectionTabs.value = settingsStore.editorSettings.colorizeConnectionTabs;
  editColorizeConnectionTabsScope.value = settingsStore.editorSettings.colorizeConnectionTabsScope;
  editTabGroupMode.value = settingsStore.editorSettings.tabGroupMode;
  editTabSortMode.value = settingsStore.editorSettings.tabSortMode;
  editTabMaxWidth.value = settingsStore.editorSettings.tabMaxWidth;
  editTabDoubleClickAction.value = settingsStore.editorSettings.tabDoubleClickAction;
  editTabGroupRows.value = settingsStore.editorSettings.tabGroupRows;
  editShowColumnCommentsInHeader.value = settingsStore.editorSettings.showColumnCommentsInHeader;
  editDataGridColumnCommentsInInfoArea.value = settingsStore.editorSettings.dataGridColumnCommentsInInfoArea;
  editShowColumnTypesInHeader.value = settingsStore.editorSettings.showColumnTypesInHeader;
  editShowColumnHeaderTooltips.value = settingsStore.editorSettings.showColumnHeaderTooltips;
  editShowResultSourceDatabase.value = settingsStore.editorSettings.showResultSourceDatabase;
  editResultTabNamingMode.value = settingsStore.editorSettings.resultTabNamingMode;
  editResultTabPreferComments.value = settingsStore.editorSettings.resultTabPreferComments;
  editDataGridShowTransposeFieldMetadata.value = settingsStore.editorSettings.dataGridShowTransposeFieldMetadata;
  editDataGridTransposeMetadataInInfoColumn.value = settingsStore.editorSettings.dataGridTransposeMetadataInInfoColumn;
  editColorizeDataGridCellTypes.value = settingsStore.editorSettings.colorizeDataGridCellTypes;
  editDataGridTypeColorSchemes.value = cloneDataGridTypeColorSchemes(settingsStore.editorSettings.dataGridTypeColorSchemes);
  editActiveDataGridTypeColorSchemeId.value = settingsStore.editorSettings.activeDataGridTypeColorSchemeId;
  editShowIndexIndicatorsInHeader.value = settingsStore.editorSettings.showIndexIndicatorsInHeader;
  editCompactColumnHeaderActions.value = settingsStore.editorSettings.compactColumnHeaderActions;
  editDataGridQuickEntry.value = settingsStore.editorSettings.dataGridQuickEntry;
  editDataGridFilterEditorView.value = settingsStore.editorSettings.dataGridFilterEditorView;
  editDataGridToolbarLayout.value = settingsStore.editorSettings.dataGridToolbarLayout;
  editDataGridKeepFilterEditorExpanded.value = settingsStore.editorSettings.dataGridKeepFilterEditorExpanded;
  editDataGridOrderByVisible.value = settingsStore.editorSettings.dataGridOrderByVisible;
  editDataGridWhereRatio.value = settingsStore.editorSettings.dataGridWhereRatio;
  editDataGridTextFilterPanelHeight.value = settingsStore.editorSettings.dataGridTextFilterPanelHeight;
  editDefaultAutoKeepResults.value = settingsStore.editorSettings.defaultAutoKeepResults;
  editPinResultTabOnClick.value = settingsStore.editorSettings.pinResultTabOnClick;
  editMultiStatementDefaultView.value = settingsStore.editorSettings.multiStatementDefaultView;
  editDefaultExplainView.value = settingsStore.editorSettings.defaultExplainView;
  editDataGridAutoTransposeSingleRow.value = settingsStore.editorSettings.dataGridAutoTransposeSingleRow;
  editDataGridCellDetailButtonVisible.value = settingsStore.editorSettings.dataGridCellDetailButtonVisible;
  editDataGridCellDetailDialogDefault.value = settingsStore.editorSettings.dataGridCellDetailDialogDefault;
  editDataGridCrosshairHighlight.value = settingsStore.editorSettings.dataGridCrosshairHighlight;
  editDataGridCrosshairRowBg.value = settingsStore.editorSettings.dataGridCrosshairRowBg;
  editDataGridCrosshairColBg.value = settingsStore.editorSettings.dataGridCrosshairColBg;
  editDataGridStripedRows.value = settingsStore.editorSettings.dataGridStripedRows;
  editDataGridZebraRowBg.value = settingsStore.editorSettings.dataGridZebraRowBg;
  editFlatteningMultiLineText.value = settingsStore.editorSettings.flatteningMultiLineText;
  editDataGridShowWhitespace.value = settingsStore.editorSettings.dataGridShowWhitespace;
  editModelGenerationTemplates.value = settingsStore.editorSettings.modelGenerationTemplates.map((template) => ({ ...template }));
  editPageSize.value = settingsStore.editorSettings.pageSize;
  editTableOpenPageSize.value = settingsStore.editorSettings.tableOpenPageSize;
  editTableOpenSortMode.value = settingsStore.editorSettings.tableOpenSortMode;
  editTableDatabaseSortDirection.value = settingsStore.editorSettings.tableDatabaseSortDirection;
  editTableLocalSortDirection.value = settingsStore.editorSettings.tableLocalSortDirection;
  editQueryResultMaxRowsEnabled.value = settingsStore.editorSettings.queryResultMaxRowsEnabled;
  editQueryResultMaxRows.value = settingsStore.editorSettings.queryResultMaxRows;
  editExternalSqlEditorMaxMb.value = settingsStore.editorSettings.externalSqlEditorMaxMb;
  editInfiniteScroll.value = settingsStore.editorSettings.infiniteScroll;
  editRegexMaxMatchCount.value = settingsStore.editorSettings.regexMaxMatchCount;
  editAutoCalculateTotalRows.value = settingsStore.editorSettings.autoCalculateTotalRows;
  editTableColumnTemplateRows.value = tableColumnTemplateRowsFromSettings(settingsStore.editorSettings.tableColumnTemplateFields);
  editShortcuts.value = normalizeShortcutSettings(settingsStore.editorSettings.shortcuts);
  editSqlFormatter.value = normalizeSqlFormatterSettings(settingsStore.editorSettings.sqlFormatter);
  sqlFormatterConfigValid.value = true;
  editSidebarActivation.value = settingsStore.editorSettings.sidebarActivation;
  editSidebarColumnDoubleClickAction.value = settingsStore.editorSettings.sidebarColumnDoubleClickAction;
  editSidebarObjectDisplay.value = settingsStore.editorSettings.sidebarObjectDisplay;
  editSidebarSimpleHideIndexes.value = settingsStore.editorSettings.sidebarSimpleHideIndexes;
  editRoutineSourceOpenMode.value = settingsStore.editorSettings.routineSourceOpenMode;
  editSidebarTableSearchEnabled.value = settingsStore.editorSettings.sidebarTableSearchEnabled;
  editSidebarSearchOpenedDatabasesOnly.value = settingsStore.editorSettings.sidebarSearchOpenedDatabasesOnly;
  editAutoSelectActiveSidebarNode.value = settingsStore.editorSettings.autoSelectActiveSidebarNode;
  editSidebarPinDefaultDatabase.value = settingsStore.editorSettings.sidebarPinDefaultDatabase;
  editSidebarBrowseObjectsOnDatabaseActivation.value = settingsStore.editorSettings.sidebarBrowseObjectsOnDatabaseActivation;
  editSidebarAutoExpandOnDatabaseActivation.value = settingsStore.editorSettings.sidebarAutoExpandOnDatabaseActivation;
  editSidebarTableClickNavigation.value = settingsStore.editorSettings.sidebarTableClickNavigation;
  editOpenTabsRestoreMode.value = settingsStore.editorSettings.openTabsRestoreMode;
  editAutoReloadRestoredDataTabsOnOpen.value = settingsStore.editorSettings.autoReloadRestoredDataTabsOnOpen;
  editDisconnectTabHandlingMode.value = settingsStore.editorSettings.disconnectTabHandlingMode;
  editDeleteConnectionTabHandlingMode.value = settingsStore.editorSettings.deleteConnectionTabHandlingMode;
  editRememberConnectionDatabaseOnDelete.value = settingsStore.editorSettings.rememberConnectionDatabaseOnDelete;
  editDeepLinkConnectionConfirmMode.value = settingsStore.editorSettings.deepLinkConnectionConfirmMode;
  editDuplicateTabTitleMode.value = settingsStore.editorSettings.duplicateTabTitleMode;
  editDataTabReuseMode.value = settingsStore.editorSettings.dataTabReuseMode;
  editOpenDataTabsNextToActive.value = settingsStore.editorSettings.openDataTabsNextToActive;
  editOpenTablesInDetachedWindow.value = settingsStore.editorSettings.openTablesInDetachedWindow;
  editPrefillNewQueryWithSelect.value = settingsStore.editorSettings.prefillNewQueryWithSelect;
  editOpenQueryOnConnectionOpen.value = settingsStore.editorSettings.openQueryOnConnectionOpen;
  editGenerateSqlIncludeDatabaseName.value = settingsStore.editorSettings.generateSqlIncludeDatabaseName;
  editGenerateSqlQuoteIdentifiers.value = settingsStore.editorSettings.generateSqlQuoteIdentifiers;
  editFormatSqlOnSqlFileSave.value = settingsStore.editorSettings.formatSqlOnSqlFileSave;
  editShowTableDdlHoverPreview.value = settingsStore.editorSettings.showTableDdlHoverPreview;
  editTableHoverLookupMode.value = settingsStore.editorSettings.tableHoverLookupMode;
  editClickTableNavigationTarget.value = settingsStore.editorSettings.clickTableNavigationTarget;
  editAutoUpdateApp.value = settingsStore.editorSettings.autoUpdateApp;
  editAutoUpdateDrivers.value = settingsStore.editorSettings.autoUpdateDrivers;
  editAutoUpdateJdbc.value = settingsStore.editorSettings.autoUpdateJdbc;
  editAutoUpdateMcp.value = settingsStore.editorSettings.autoUpdateMcp;
  editAutoUpdatePlugins.value = settingsStore.editorSettings.autoUpdatePlugins;
  editSidebarHiddenTablePrefixes.value = settingsStore.editorSettings.sidebarHiddenTablePrefixes.join("\n");
  editSidebarCopyTableNameSeparator.value = settingsStore.editorSettings.sidebarCopyTableNameSeparator;
  editSidebarCopyTableNameIncludeSchema.value = settingsStore.editorSettings.sidebarCopyTableNameIncludeSchema;
  editRedisKeyTemplates.value = normalizeRedisKeyTemplates(settingsStore.editorSettings.redisKeyTemplates).join("\n");
  editRedisDatabaseDisplayLimit.value = settingsStore.editorSettings.redisDatabaseDisplayLimit;
  editSidebarObjectInfoMode.value = settingsStore.editorSettings.sidebarObjectInfoMode;
  editSidebarAllowHorizontalScroll.value = settingsStore.editorSettings.sidebarAllowHorizontalScroll;
  editSidebarShowConnectionEndpoints.value = settingsStore.editorSettings.sidebarShowConnectionEndpoints;
  editSidebarHoverEnabled.value = settingsStore.editorSettings.sidebarHoverEnabled;
  editSidebarHoverDelay.value = settingsStore.editorSettings.sidebarHoverDelay;
  editSidebarShowTooltips.value = settingsStore.editorSettings.sidebarShowTooltips;
  editSidebarIndent.value = settingsStore.editorSettings.sidebarIndent;
  editSidebarFontSize.value = settingsStore.editorSettings.sidebarFontSize;
  editSidebarDensity.value = settingsStore.editorSettings.sidebarDensity;
  editSidebarConnectionIconStyle.value = settingsStore.editorSettings.sidebarConnectionIconStyle;
  editExportBatchSize.value = settingsStore.editorSettings.exportBatchSize;
  editPreferredExportPath.value = settingsStore.editorSettings.preferredExportPath;
  editDamengClientBinDir.value = settingsStore.editorSettings.damengClientBinDir;
  editAutoOpenExportFolder.value = settingsStore.editorSettings.autoOpenExportFolder;
  editApplyColumnFormattersOnExport.value = settingsStore.editorSettings.applyColumnFormattersOnExport;
  editCsvWithoutBom.value = settingsStore.editorSettings.csvWithoutBom;
  editCsvQuoteMode.value = settingsStore.editorSettings.csvQuoteMode;
  editCsvNullMode.value = settingsStore.editorSettings.csvNullMode;
  editQueryResultExportFileNameSource.value = settingsStore.editorSettings.queryResultExportFileNameSource;
  editGlobalNumberGrouping.value = settingsStore.editorSettings.globalNumberGrouping;
  editGlobalDateTimeDisplayFormat.value = settingsStore.editorSettings.globalDateTimeDisplayFormat;
  editGlobalDateTimeExportFormat.value = settingsStore.editorSettings.globalDateTimeExportFormat;
  editGlobalDateTimeImportFormat.value = settingsStore.editorSettings.globalDateTimeImportFormat;
  editExportRowLimitEnabled.value = settingsStore.editorSettings.exportRowLimitEnabled;
  editExportRowLimit.value = settingsStore.editorSettings.exportRowLimit;
  editQueryExportKeysetOptimizationEnabled.value = settingsStore.editorSettings.queryExportKeysetOptimizationEnabled;
  editUpdateDownloadSource.value = settingsStore.editorSettings.updateDownloadSource;
  editUpdateChannel.value = settingsStore.editorSettings.updateChannel;
  editToolbarItems.value = { ...settingsStore.editorSettings.toolbarItems };
  editToolbarItemOrder.value = [...settingsStore.editorSettings.toolbarItemOrder];
  editSnippets.value = settingsStore.editorSettings.snippets.map(editableSnippet);
  editSnippetTriggerKey.value = settingsStore.editorSettings.snippetTriggerKey;
  editSqlShortcuts.value = mergeDefaultSqlShortcuts(settingsStore.editorSettings.sqlShortcuts.map(editableSqlShortcut));
  editSqlVariableSubstitutionEnabled.value = settingsStore.editorSettings.sqlVariableSubstitutionEnabled;
  editSqlVariableSyntaxOverrides.value = normalizeSqlVariableSyntaxOverrides(settingsStore.editorSettings.sqlVariableSyntaxOverrides);
  editClickTableNavigationTarget.value = settingsStore.editorSettings.clickTableNavigationTarget;
  editObjectBrowserAutoOpenDetailPanel.value = settingsStore.editorSettings.objectBrowserAutoOpenDetailPanel;
  editEditorSettingsBase.value = editorSettingsDraftFromSettings(settingsStore.editorSettings);
  hasImportedSettingsPendingApply.value = false;
}

// Mirror of syncEditorSettingsDraftFromStore for loading draft values into
// the edit refs. Draft values are already settings-shaped and normalized, so
// this only performs the ref-specific representations (joined textarea
// strings, grid rows, editable snippet copies). Accepts a key subset so a
// partial update (settings import) writes exactly the listed refs and leaves
// every other in-progress edit untouched. The base snapshot is intentionally
// left untouched: changed values stay unapplied until the user clicks Apply,
// exactly like hand-edited draft values.
const editorSettingsDraftRefs: EditorSettingsDraftRefMap = {
  fontFamily: editFontFamily,
  fontSize: editFontSize,
  tableFontFamily: editTableFontFamily,
  uiFontFamily: editUiFontFamily,
  uiScale: editUiScale,
  fontSmoothing: editFontSmoothing,
  theme: editTheme,
  backgroundImage: editBackgroundImage,
  customThemes: editCustomThemes,
  activeCustomThemeId: editActiveCustomThemeId,
  executeMode: editExecuteMode,
  executeAllOnBlankLine: editExecuteAllOnBlankLine,
  showExecutionTargetPicker: editShowExecutionTargetPicker,
  showStatementRunButtons: editShowStatementRunButtons,
  locateCursorOnGutterExecute: editLocateCursorOnGutterExecute,
  showLineNumbers: editShowLineNumbers,
  showCurrentStatementFrame: editShowCurrentStatementFrame,
  showInsertValueHints: editShowInsertValueHints,
  showConnectionGroupPath: editShowConnectionGroupPath,
  autoAliasTables: editAutoAliasTables,
  qualifyColumnCompletions: editQualifyColumnCompletions,
  batchColumnSelectionIncludeComments: editBatchColumnSelectionIncludeComments,
  tableCompletionSchemaQualification: editTableCompletionSchemaQualification,
  insertSpaceAfterCompletion: editInsertSpaceAfterCompletion,
  sqlServerSpaceConfirmsCompletion: editSqlServerSpaceConfirmsCompletion,
  functionCompletionIncludeParams: editFunctionCompletionIncludeParams,
  sequenceCompletionEnabled: editSequenceCompletionEnabled,
  sortCompletionColumnsAlphabetically: editSortCompletionColumnsAlphabetically,
  selectFirstCompletionOnOpen: editSelectFirstCompletionOnOpen,
  completionAutoActivationDelayMs: editCompletionAutoActivationDelayMs,
  wordWrap: editWordWrap,
  showWhitespace: editShowWhitespace,
  ddlOpenMode: editDdlOpenMode,
  vimModeEnabled: editVimModeEnabled,
  caretBrowsingEnabled: editCaretBrowsingEnabled,
  doubleClickStringSelectionMode: editDoubleClickStringSelectionMode,
  autoCloseBrackets: editAutoCloseBrackets,
  restoreSqlFromSourcePasteEnabled: editRestoreSqlFromSourcePasteEnabled,
  sqlSemanticDiagnosticsMode: editSqlSemanticDiagnosticsMode,
  confirmDangerousSqlExecution: editConfirmDangerousSqlExecution,
  confirmUnsavedSqlClose: editConfirmUnsavedSqlClose,
  appCloseUnsavedTabsMode: editAppCloseUnsavedTabsMode,
  savedSqlOpenTargetMode: editSavedSqlOpenTargetMode,
  aiSqlApplyTargetMode: editAiSqlApplyTargetMode,
  welcomePageMode: editWelcomePageMode,
  appLayout: editAppLayout,
  webLogoPosition: editWebLogoPosition,
  tabLayout: editTabLayout,
  tabWrapMaxRows: editTabWrapMaxRows,
  crossWindowTabDragPreviewEnabled: editCrossWindowTabDragPreviewEnabled,
  tabPlacement: editTabPlacement,
  colorizeConnectionTabs: editColorizeConnectionTabs,
  colorizeConnectionTabsScope: editColorizeConnectionTabsScope,
  tabGroupMode: editTabGroupMode,
  tabSortMode: editTabSortMode,
  tabMaxWidth: editTabMaxWidth,
  tabDoubleClickAction: editTabDoubleClickAction,
  tabGroupRows: editTabGroupRows,
  showColumnCommentsInHeader: editShowColumnCommentsInHeader,
  dataGridColumnCommentsInInfoArea: editDataGridColumnCommentsInInfoArea,
  showColumnTypesInHeader: editShowColumnTypesInHeader,
  showColumnHeaderTooltips: editShowColumnHeaderTooltips,
  showResultSourceDatabase: editShowResultSourceDatabase,
  resultTabNamingMode: editResultTabNamingMode,
  resultTabPreferComments: editResultTabPreferComments,
  dataGridShowTransposeFieldMetadata: editDataGridShowTransposeFieldMetadata,
  dataGridTransposeMetadataInInfoColumn: editDataGridTransposeMetadataInInfoColumn,
  colorizeDataGridCellTypes: editColorizeDataGridCellTypes,
  dataGridTypeColorSchemes: editDataGridTypeColorSchemes,
  activeDataGridTypeColorSchemeId: editActiveDataGridTypeColorSchemeId,
  showIndexIndicatorsInHeader: editShowIndexIndicatorsInHeader,
  compactColumnHeaderActions: editCompactColumnHeaderActions,
  dataGridQuickEntry: editDataGridQuickEntry,
  dataGridFilterEditorView: editDataGridFilterEditorView,
  dataGridToolbarLayout: editDataGridToolbarLayout,
  dataGridKeepFilterEditorExpanded: editDataGridKeepFilterEditorExpanded,
  dataGridOrderByVisible: editDataGridOrderByVisible,
  dataGridWhereRatio: editDataGridWhereRatio,
  dataGridTextFilterPanelHeight: editDataGridTextFilterPanelHeight,
  defaultAutoKeepResults: editDefaultAutoKeepResults,
  pinResultTabOnClick: editPinResultTabOnClick,
  multiStatementDefaultView: editMultiStatementDefaultView,
  defaultExplainView: editDefaultExplainView,
  dataGridAutoTransposeSingleRow: editDataGridAutoTransposeSingleRow,
  dataGridCellDetailButtonVisible: editDataGridCellDetailButtonVisible,
  dataGridCellDetailDialogDefault: editDataGridCellDetailDialogDefault,
  dataGridCrosshairHighlight: editDataGridCrosshairHighlight,
  dataGridCrosshairRowBg: editDataGridCrosshairRowBg,
  dataGridCrosshairColBg: editDataGridCrosshairColBg,
  dataGridStripedRows: editDataGridStripedRows,
  dataGridZebraRowBg: editDataGridZebraRowBg,
  pageSize: editPageSize,
  tableOpenPageSize: editTableOpenPageSize,
  tableOpenSortMode: editTableOpenSortMode,
  tableDatabaseSortDirection: editTableDatabaseSortDirection,
  tableLocalSortDirection: editTableLocalSortDirection,
  queryResultMaxRowsEnabled: editQueryResultMaxRowsEnabled,
  queryResultMaxRows: editQueryResultMaxRows,
  externalSqlEditorMaxMb: editExternalSqlEditorMaxMb,
  infiniteScroll: editInfiniteScroll,
  regexMaxMatchCount: editRegexMaxMatchCount,
  autoCalculateTotalRows: editAutoCalculateTotalRows,
  flatteningMultiLineText: editFlatteningMultiLineText,
  dataGridShowWhitespace: editDataGridShowWhitespace,
  shortcuts: editShortcuts,
  sqlFormatter: editSqlFormatter,
  sidebarActivation: editSidebarActivation,
  sidebarColumnDoubleClickAction: editSidebarColumnDoubleClickAction,
  sidebarObjectDisplay: editSidebarObjectDisplay,
  sidebarSimpleHideIndexes: editSidebarSimpleHideIndexes,
  routineSourceOpenMode: editRoutineSourceOpenMode,
  sidebarTableSearchEnabled: editSidebarTableSearchEnabled,
  sidebarSearchOpenedDatabasesOnly: editSidebarSearchOpenedDatabasesOnly,
  autoSelectActiveSidebarNode: editAutoSelectActiveSidebarNode,
  sidebarPinDefaultDatabase: editSidebarPinDefaultDatabase,
  sidebarBrowseObjectsOnDatabaseActivation: editSidebarBrowseObjectsOnDatabaseActivation,
  sidebarAutoExpandOnDatabaseActivation: editSidebarAutoExpandOnDatabaseActivation,
  sidebarTableClickNavigation: editSidebarTableClickNavigation,
  openTabsRestoreMode: editOpenTabsRestoreMode,
  autoReloadRestoredDataTabsOnOpen: editAutoReloadRestoredDataTabsOnOpen,
  disconnectTabHandlingMode: editDisconnectTabHandlingMode,
  deleteConnectionTabHandlingMode: editDeleteConnectionTabHandlingMode,
  rememberConnectionDatabaseOnDelete: editRememberConnectionDatabaseOnDelete,
  deepLinkConnectionConfirmMode: editDeepLinkConnectionConfirmMode,
  duplicateTabTitleMode: editDuplicateTabTitleMode,
  dataTabReuseMode: editDataTabReuseMode,
  openDataTabsNextToActive: editOpenDataTabsNextToActive,
  openTablesInDetachedWindow: editOpenTablesInDetachedWindow,
  prefillNewQueryWithSelect: editPrefillNewQueryWithSelect,
  openQueryOnConnectionOpen: editOpenQueryOnConnectionOpen,
  generateSqlIncludeDatabaseName: editGenerateSqlIncludeDatabaseName,
  generateSqlQuoteIdentifiers: editGenerateSqlQuoteIdentifiers,
  formatSqlOnSqlFileSave: editFormatSqlOnSqlFileSave,
  showTableDdlHoverPreview: editShowTableDdlHoverPreview,
  tableHoverLookupMode: editTableHoverLookupMode,
  updateNotificationsEnabled: editAutoUpdateApp,
  autoDownloadUpdates: editAutoUpdateApp,
  autoUpdateApp: editAutoUpdateApp,
  autoUpdateDrivers: editAutoUpdateDrivers,
  autoUpdateJdbc: editAutoUpdateJdbc,
  autoUpdateMcp: editAutoUpdateMcp,
  autoUpdatePlugins: editAutoUpdatePlugins,
  sidebarObjectInfoMode: editSidebarObjectInfoMode,
  sidebarAllowHorizontalScroll: editSidebarAllowHorizontalScroll,
  sidebarShowConnectionEndpoints: editSidebarShowConnectionEndpoints,
  sidebarHoverEnabled: editSidebarHoverEnabled,
  sidebarHoverDelay: editSidebarHoverDelay,
  sidebarShowTooltips: editSidebarShowTooltips,
  sidebarIndent: editSidebarIndent,
  sidebarFontSize: editSidebarFontSize,
  sidebarDensity: editSidebarDensity,
  sidebarConnectionIconStyle: editSidebarConnectionIconStyle,
  sidebarHiddenTablePrefixes: editSidebarHiddenTablePrefixes,
  sidebarCopyTableNameSeparator: editSidebarCopyTableNameSeparator,
  sidebarCopyTableNameIncludeSchema: editSidebarCopyTableNameIncludeSchema,
  redisKeyTemplates: editRedisKeyTemplates,
  redisDatabaseDisplayLimit: editRedisDatabaseDisplayLimit,
  exportBatchSize: editExportBatchSize,
  preferredExportPath: editPreferredExportPath,
  damengClientBinDir: editDamengClientBinDir,
  autoOpenExportFolder: editAutoOpenExportFolder,
  applyColumnFormattersOnExport: editApplyColumnFormattersOnExport,
  csvWithoutBom: editCsvWithoutBom,
  csvQuoteMode: editCsvQuoteMode,
  csvNullMode: editCsvNullMode,
  queryResultExportFileNameSource: editQueryResultExportFileNameSource,
  exportRowLimitEnabled: editExportRowLimitEnabled,
  exportRowLimit: editExportRowLimit,
  queryExportKeysetOptimizationEnabled: editQueryExportKeysetOptimizationEnabled,
  globalNumberGrouping: editGlobalNumberGrouping,
  globalDateTimeDisplayFormat: editGlobalDateTimeDisplayFormat,
  globalDateTimeExportFormat: editGlobalDateTimeExportFormat,
  globalDateTimeImportFormat: editGlobalDateTimeImportFormat,
  updateDownloadSource: editUpdateDownloadSource,
  updateChannel: editUpdateChannel,
  toolbarItems: editToolbarItems,
  toolbarItemOrder: editToolbarItemOrder,
  snippets: editSnippets,
  snippetTriggerKey: editSnippetTriggerKey,
  sqlShortcuts: editSqlShortcuts,
  sqlVariableSubstitutionEnabled: editSqlVariableSubstitutionEnabled,
  sqlVariableSyntaxOverrides: editSqlVariableSyntaxOverrides,
  continueOnErrorOnBatch: editContinueOnErrorOnBatch,
  clickTableNavigationTarget: editClickTableNavigationTarget,
  objectBrowserAutoOpenDetailPanel: editObjectBrowserAutoOpenDetailPanel,
  completionTriggerMode: editCompletionTriggerMode,
  completionMatchMode: editCompletionMatchMode,
  excludedCompletionItems: editExcludedCompletionItems,
  defaultTransactionMode: editDefaultTransactionMode,
  keepExplicitTransactionInAutoCommit: editKeepExplicitTransactionInAutoCommit,
  globalConnectTimeoutSecs: editGlobalConnectTimeoutSecs,
  globalQueryTimeoutSecs: editGlobalQueryTimeoutSecs,
  tableColumnTemplateFields: editTableColumnTemplateRows,
  modelGenerationTemplates: editModelGenerationTemplates,
};

function applyEditorSettingsKeysToRefs(draft: EditorSettingsDraft, keys: readonly EditorSettingsDraftKey[]) {
  applyEditorSettingsDraftToRefs(draft, keys, editorSettingsDraftRefs, {
    customThemes: (value) => [...(value as CustomTheme[])],
    dataGridTypeColorSchemes: (value) => cloneDataGridTypeColorSchemes(value as DataGridTypeColorScheme[]),
    tableColumnTemplateFields: (value) => tableColumnTemplateRowsFromSettings(value as string[]),
    modelGenerationTemplates: (value) => (value as EditorSettings["modelGenerationTemplates"]).map((template) => ({ ...template })),
    shortcuts: (value) => normalizeShortcutSettings(value as Parameters<typeof normalizeShortcutSettings>[0]),
    sqlFormatter: (value) => normalizeSqlFormatterSettings(value as SqlFormatterSettings),
    sidebarHiddenTablePrefixes: (value) => (value as string[]).join("\n"),
    excludedCompletionItems: (value) => (value as string[]).join("\n"),
    redisKeyTemplates: (value) => normalizeRedisKeyTemplates(value as string[]).join("\n"),
    toolbarItems: (value) => ({ ...(value as EditorSettings["toolbarItems"]) }),
    toolbarItemOrder: (value) => [...(value as EditorSettings["toolbarItemOrder"])],
    snippets: (value) => (value as SqlSnippet[]).map(editableSnippet),
    sqlShortcuts: (value) => mergeDefaultSqlShortcuts((value as SqlShortcutAction[]).map(editableSqlShortcut)),
    sqlVariableSyntaxOverrides: (value) => normalizeSqlVariableSyntaxOverrides(value as EditorSettings["sqlVariableSyntaxOverrides"]),
    backgroundImage: (value) => cloneBackgroundImageDraft(value as BackgroundImageSettings),
  });
  if (keys.includes("sqlSemanticDiagnosticsMode")) {
    editSqlSemanticDiagnosticsEnabled.value = editSqlSemanticDiagnosticsMode.value !== "disabled";
  }
}
// Sync from store when dialog opens
watch(
  () => settingsVisible.value,
  (open) => {
    if (open) {
      syncEditorSettingsDraftFromStore();
      void historyRetention.load();
      editShowTrayIcon.value = settingsStore.desktopSettings.show_tray_icon;
      editLinuxFloatingFrameEnabled.value = settingsStore.desktopSettings.linux_floating_frame_enabled ?? true;
      editQuitOnClose.value = settingsStore.desktopSettings.quit_on_close;
      editIconTheme.value = settingsStore.desktopSettings.icon_theme;
      editDebugLoggingEnabled.value = settingsStore.desktopSettings.debug_logging_enabled;
      editMetadataCacheMaxMemoryMb.value = settingsStore.desktopSettings.metadata_cache_max_memory_mb;
      editDuckDbWorkerProcessIsolation.value = settingsStore.desktopSettings.duckdb_worker_process_isolation;
      editSidebarTablePageSize.value = settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE;
    } else {
      historyRetention.discard();
      clearThemePaletteOptionPreview();
      clearUiFontOptionPreview();
      restoreLocaleOptionPreview();
    }
  },
  { immediate: true },
);

watch(
  () => settingsStore.settingsPageActive,
  (active) => {
    if (isSettingsPage.value && !active) {
      clearThemePaletteOptionPreview();
      clearUiFontOptionPreview();
      restoreLocaleOptionPreview();
    }
  },
  { immediate: true },
);

watch(
  () => settingsStore.editorSettings,
  () => {
    if (settingsVisible.value && !hasEditorDraftChanges.value) {
      syncEditorSettingsDraftFromStore();
    }
  },
  { deep: true },
);

// 行 → 同作用域冲突对象（必顶阻断）。保留 map 形态是为了能算“重复对数”：
// 行级列表会把同一对重复计两次（双向各一次），而摘要文案说的是“几组重复”。
const shortcutConflictMap = computed(() => {
  const conflicts: Partial<Record<ShortcutActionId, ShortcutActionId>> = {};
  for (const definition of SHORTCUT_DEFINITIONS) {
    const conflict = findShortcutConflict(definition.id, editShortcuts.value[definition.id], editShortcuts.value);
    if (conflict) conflicts[definition.id] = conflict;
  }
  return conflicts;
});
const shortcutConflicts = computed(() => Object.keys(shortcutConflictMap.value) as ShortcutActionId[]);
// 行 → 跨作用域同键对象（**仅提示**，不进应用门禁）。不同作用域共用组合是
// 有意的设计（find / focusSearch 默认都是 Mod+F，运行时按焦点路由），所以这里
// 只用于展示；normalizeShortcutSettings 的占用判定依旧只看同作用域。
const crossScopeShortcutConflicts = computed(() => findCrossScopeShortcutConflicts(editShortcuts.value));
const shortcutConflictPairCount = computed(() => countShortcutConflictPairs(shortcutConflictMap.value));
const sqlShortcutConflicts = computed(() => findSqlShortcutConflicts(editSqlShortcuts.value, editShortcuts.value));
const hasSqlShortcutConflicts = computed(() => sqlShortcutConflicts.value.length > 0);
const shortcutSearchQuery = ref("");
// #11787：快捷键页签的「键盘录入」态。录入结果写进上面同一个搜索框，因此过滤、
// 冲突徽章、作用域分组、空态全部沿用既有管线，不新增第二套过滤口径。
const shortcutRecording = ref(false);
// 录入态下窗口是否处于激活状态。窗口不在前台时按下的键会被其它应用（或系统）先拿走，
// DBX 收不到任何事件——提示行必须把这件事说出来，否则「静默待命」看起来就是功能失灵。
const shortcutRecordingWindowActive = ref(true);
// 录入态靠「焦点元素带 data-shortcut-recorder」让 App.vue 的两个 capture 阶段
// 全局快捷键处理器让路（见 App.vue 的 handleGlobalSearchKeydownCapture）。属性只在
// 录入态渲染：非录入时焦点停在这个按钮上的行为与普通按钮完全一致。
const SHORTCUT_RECORDER_SELECTOR = '[data-settings-search-id="shortcuts"] [data-shortcut-recorder]';
const collapsedShortcutScopes = ref<Set<ShortcutScope>>(new Set());
const formatterEditorShortcutIds: ShortcutActionId[] = [
  "formatSql",
  "toggleLineComment",
  "toggleLineCommentAndAdvance",
  "find",
  "replace",
  "saveSql",
  "acceptCompletion",
  "triggerCompletion",
  "indentMore",
  "indentLess",
  "insertLineBelow",
  "duplicateLine",
  "deleteLine",
  "moveLineUp",
  "moveLineDown",
  "copyLineUp",
  "copyLineDown",
  "undo",
  "redo",
  "selectAll",
  "uppercaseSelection",
  "lowercaseSelection",
  "toggleCaseSelection",
  "toggleFold",
  "foldAll",
  "unfoldAll",
];
const formatterEditorShortcutDefinitions = computed(() => formatterEditorShortcutIds.map((id) => SHORTCUT_DEFINITIONS.find((definition) => definition.id === id)).filter((definition): definition is (typeof SHORTCUT_DEFINITIONS)[number] => !!definition));
const filteredShortcutDefinitions = computed(() => {
  const query = shortcutSearchQuery.value.trim().toLowerCase();
  if (!query) return SHORTCUT_DEFINITIONS;
  // #11632：组合键单独按“去空白”形式比较，用户写 Ctrl+T / Ctrl + T / ⌘T 都能命中。
  // ID、功能名、作用域仍按原文匹配——把 query 整体去空白会让 "new query" 这类多词标签失配。
  const shortcutQuery = normalizeShortcutSearch(shortcutSearchQuery.value);
  return SHORTCUT_DEFINITIONS.filter((definition) => {
    const scope = t(shortcutScopeLabelKey(definition.scope));
    const shortcut = formatShortcutPill(editShortcuts.value[definition.id]);
    if (normalizeShortcutSearch(shortcut).includes(shortcutQuery)) return true;
    return [definition.id, t(definition.labelKey), scope].some((value) => value.toLowerCase().includes(query));
  });
});

// 搜索时顶部徽章与组头摘要要和列表同口径：冲突判定仍全局（上面两个 find* 的
// 输入不变），展示层只统计“可见行或其冲突对方”参与的冲突，清空搜索即恢复
// 全局。应用门禁（页脚“冲突阻止应用”与 Apply 禁用）刻意保持全局口径，不随
// 搜索缩小——保存约束与当前视图无关。
const shortcutSearchActive = computed(() => shortcutSearchQuery.value.trim().length > 0);
const visibleShortcutIds = computed(() => new Set(filteredShortcutDefinitions.value.map((definition) => definition.id)));
const visibleShortcutConflictMap = computed(() => (shortcutSearchActive.value ? filterShortcutConflictsByVisibleIds(shortcutConflictMap.value, visibleShortcutIds.value) : shortcutConflictMap.value));
const visibleCrossScopeShortcutConflicts = computed(() => (shortcutSearchActive.value ? filterShortcutConflictsByVisibleIds(crossScopeShortcutConflicts.value, visibleShortcutIds.value) : crossScopeShortcutConflicts.value));
const visibleShortcutConflictIds = computed(() => Object.keys(visibleShortcutConflictMap.value) as ShortcutActionId[]);
const visibleCrossScopeShortcutConflictIds = computed(() => Object.keys(visibleCrossScopeShortcutConflicts.value) as ShortcutActionId[]);
const visibleShortcutConflictPairCount = computed(() => countShortcutConflictPairs(visibleShortcutConflictMap.value));
const visibleCrossScopeShortcutPairCount = computed(() => countShortcutConflictPairs(visibleCrossScopeShortcutConflicts.value));

// 二级归类：快捷键页签按作用域分组展示。顺序即运行时优先级——越外层先响应，
// 用户读到的顺序与事件实际分发顺序一致。
const SHORTCUT_SCOPE_ORDER: readonly ShortcutScope[] = ["global", "debug", "editor", "grid", "search", "sidebar"];

function shortcutScopeLabelKey(scope: ShortcutScope): string {
  if (scope === "debug") return "plDebug.start.title";
  return `settings.shortcutScope${scope[0].toUpperCase()}${scope.slice(1)}`;
}

function shortcutScopeHintKey(scope: ShortcutScope): string {
  if (scope === "debug") return "plDebug.shortcutsHint";
  return `settings.shortcutScopeHint${scope[0].toUpperCase()}${scope.slice(1)}`;
}

function shortcutScopeIcon(scope: ShortcutScope) {
  switch (scope) {
    case "global":
      return Globe;
    case "debug":
    case "editor":
      return Code;
    case "grid":
      return Table;
    case "search":
      return Search;
    default:
      return PanelLeft;
  }
}

interface ShortcutScopeGroup {
  scope: ShortcutScope;
  label: string;
  hint: string;
  definitions: ShortcutDefinition[];
  unboundCount: number;
  conflictCount: number;
  crossScopeCount: number;
  conflictPairCount: number;
  crossScopePairCount: number;
}

// 计数一律基于“当前可见行”（受搜索过滤影响）：组头是它下方那份列表的摘要，
// 拿全局总数会导致搜索时组头数目与实际行数对不上。
const shortcutScopeGroups = computed<ShortcutScopeGroup[]>(() =>
  SHORTCUT_SCOPE_ORDER.map((scope) => {
    const definitions = filteredShortcutDefinitions.value.filter((definition) => definition.scope === scope);
    // 组内“N 组重复”与上方徽章同口径：判定全局，统计只看“可见行或其冲突对方”。
    const groupIds = new Set(definitions.map((definition) => definition.id));
    return {
      scope,
      label: t(shortcutScopeLabelKey(scope)),
      hint: t(shortcutScopeHintKey(scope)),
      definitions,
      unboundCount: definitions.filter((definition) => !editShortcuts.value[definition.id]).length,
      conflictCount: definitions.filter((definition) => shortcutConflictMap.value[definition.id]).length,
      crossScopeCount: definitions.filter((definition) => (crossScopeShortcutConflicts.value[definition.id] ?? []).length > 0).length,
      conflictPairCount: countShortcutConflictPairs(filterShortcutConflictsByVisibleIds(shortcutConflictMap.value, groupIds)),
      crossScopePairCount: countShortcutConflictPairs(filterShortcutConflictsByVisibleIds(crossScopeShortcutConflicts.value, groupIds)),
    };
  }).filter((group) => group.definitions.length > 0),
);

function shortcutScopeContentId(scope: ShortcutScope): string {
  return `shortcut-scope-content-${scope}`;
}

function isShortcutScopeExpanded(group: ShortcutScopeGroup): boolean {
  // Keep manually collapsed groups visible while searching so matching rows
  // cannot be hidden. The Set itself is left untouched, so clearing search
  // restores the user's previous collapsed state.
  return shortcutSearchQuery.value.trim().length > 0 || !collapsedShortcutScopes.value.has(group.scope);
}

function toggleShortcutScope(scope: ShortcutScope) {
  const next = new Set(collapsedShortcutScopes.value);
  if (next.has(scope)) next.delete(scope);
  else next.add(scope);
  collapsedShortcutScopes.value = next;
}

function isShortcutModified(definition: ShortcutDefinition): boolean {
  return editShortcuts.value[definition.id] !== definition.defaultShortcut;
}

function shortcutDefinitionById(actionId: ShortcutActionId): ShortcutDefinition | undefined {
  return SHORTCUT_DEFINITIONS.find((definition) => definition.id === actionId);
}

// 同作用域冲突的浮层文案：说清“与谁重复”与“为什么必须改”。
function shortcutConflictTooltipText(definition: ShortcutDefinition): string {
  const partnerId = shortcutConflictMap.value[definition.id];
  const partner = partnerId ? shortcutDefinitionById(partnerId) : undefined;
  if (!partner) return "";
  return t("settings.shortcutConflictTooltip", { label: t(partner.labelKey), scope: t(shortcutScopeLabelKey(partner.scope)) });
}

// 跨作用域同键的浮层文案：列全对方动作及其作用域，并说明“无需处理”。
function shortcutCrossScopeTooltipText(definition: ShortcutDefinition): string {
  const others = crossScopeShortcutConflicts.value[definition.id] ?? [];
  const targets = others
    .map((actionId) => shortcutDefinitionById(actionId))
    .filter((partner): partner is ShortcutDefinition => !!partner)
    .map((partner) => `${t(shortcutScopeLabelKey(partner.scope))} · ${t(partner.labelKey)}`)
    .join(t("settings.shortcutCrossScopeTooltipSeparator"));
  if (!targets) return "";
  return t("settings.shortcutCrossScopeTooltip", { targets });
}

function shortcutHasCrossScopeConflict(definition: ShortcutDefinition): boolean {
  return (crossScopeShortcutConflicts.value[definition.id] ?? []).length > 0;
}

// 行级浮层的唯一入口：优先讲阻断性冲突（同作用域），其次才是跨作用域提示。
// 返回空串时 LightTooltip 不展示（hasContent 为假），无需额外开关。
function shortcutConflictHintText(definition: ShortcutDefinition): string {
  return shortcutConflictTooltipText(definition) || shortcutCrossScopeTooltipText(definition);
}
const hasShortcutConflicts = computed(() => shortcutConflicts.value.length > 0);
const shortcutsChanged = computed(() => JSON.stringify(editShortcuts.value) !== JSON.stringify(editEditorSettingsBase.value.shortcuts));
const sqlShortcutsChanged = computed(() => JSON.stringify(editSqlShortcuts.value) !== JSON.stringify(editEditorSettingsBase.value.sqlShortcuts));
const duckDbWorkerSettingsRequireRestart = computed(() => editDuckDbWorkerProcessIsolation.value !== startupDuckDbWorkerProcessIsolation.value || normalizeDuckDbWorkerMaxProcesses(editDuckDbWorkerMaxProcesses.value) !== startupDuckDbWorkerMaxProcesses.value);
const hasBlockingShortcutConflicts = computed(() => {
  const shortcutDraftTouched = shortcutsChanged.value || sqlShortcutsChanged.value;
  if (!shortcutDraftTouched) return false;
  return hasShortcutConflicts.value || hasSqlShortcutConflicts.value;
});
const hasBlockingFormatterConfig = computed(() => activeSettingsTab.value === "formatter" && !sqlFormatterConfigValid.value);
// 上限小于每页行数时该组合一定不会生效，提示与 aria-invalid 始终跟随这一事实。
const queryResultRowLimitViolated = computed(() => editQueryResultMaxRowsEnabled.value && editQueryResultMaxRows.value < editPageSize.value);
// 但只有用户在本对话框里动过相关草稿时才拦截「应用」：结果网格右下角的「设为默认」
// 可以在不改动本对话框的情况下先落盘 pageSize，若仍然拦截，用户只想换字体/主题也会
// 被永久禁用的「应用」按钮挡住（issue #9994）。与上方快捷键冲突的判定口径保持一致。
const queryResultRowLimitDraftTouched = computed(
  () =>
    editQueryResultMaxRowsEnabled.value !== editEditorSettingsBase.value.queryResultMaxRowsEnabled ||
    normalizeQueryResultMaxRowsDraft(editQueryResultMaxRows.value) !== normalizeQueryResultMaxRowsDraft(editEditorSettingsBase.value.queryResultMaxRows) ||
    normalizeTableOpenPageSizeDraft(editPageSize.value) !== normalizeTableOpenPageSizeDraft(editEditorSettingsBase.value.pageSize),
);
const hasBlockingQueryResultRowLimit = computed(() => queryResultRowLimitViolated.value && queryResultRowLimitDraftTouched.value);
const hasApplyBlocker = computed(() => historyRetention.invalid.value || historyRetentionSaving.value || hasBlockingShortcutConflicts.value || hasBlockingFormatterConfig.value || hasBlockingQueryResultRowLimit.value);

function hasChanges(): boolean {
  return (
    historyRetention.changed.value ||
    hasImportedSettingsPendingApply.value ||
    hasEditorDraftChanges.value ||
    editLinuxFloatingFrameEnabled.value !== (settingsStore.desktopSettings.linux_floating_frame_enabled ?? true) ||
    editShowTrayIcon.value !== settingsStore.desktopSettings.show_tray_icon ||
    editQuitOnClose.value !== settingsStore.desktopSettings.quit_on_close ||
    editIconTheme.value !== settingsStore.desktopSettings.icon_theme ||
    editDebugLoggingEnabled.value !== settingsStore.desktopSettings.debug_logging_enabled ||
    editMetadataCacheMaxMemoryMb.value !== settingsStore.desktopSettings.metadata_cache_max_memory_mb ||
    editDuckDbWorkerProcessIsolation.value !== settingsStore.desktopSettings.duckdb_worker_process_isolation ||
    normalizeDuckDbWorkerMaxProcesses(editDuckDbWorkerMaxProcesses.value) !== settingsStore.desktopSettings.duckdb_worker_max_processes ||
    editSidebarTablePageSize.value !== (settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE)
  );
}

async function persistSettings() {
  if (hasApplyBlocker.value) return;
  await historyRetention.save();
  editSidebarHoverDelay.value = normalizeSidebarHoverDelay(editSidebarHoverDelay.value);
  commitCompletionAutoActivationDelayInput();
  const editorSettingsPatch = editorSettingsPatchFromDraft(currentEditorSettingsDraft(), editEditorSettingsBase.value);
  const sidebarObjectDisplayChanged = editorSettingsPatch.sidebarObjectDisplay !== undefined && editorSettingsPatch.sidebarObjectDisplay !== settingsStore.editorSettings.sidebarObjectDisplay;
  const sidebarTablePageSizeChanged = editSidebarTablePageSize.value !== (settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE);
  if (Object.keys(editorSettingsPatch).length > 0) {
    settingsStore.updateEditorSettings(editorSettingsPatch);
    await settingsStore.persistEditorSettings();
    editEditorSettingsBase.value = editorSettingsDraftFromSettings(settingsStore.editorSettings);
    // updateEditorSettings clamps out-of-range values; reflect the clamped
    // result back into the input so an out-of-range draft doesn't keep
    // reporting unsaved changes after a successful apply.
    editRedisDatabaseDisplayLimit.value = settingsStore.editorSettings.redisDatabaseDisplayLimit;
    editPreferredExportPath.value = settingsStore.editorSettings.preferredExportPath;
    editDamengClientBinDir.value = settingsStore.editorSettings.damengClientBinDir;
    // 同理：落盘口径可能改写键位（跨平台默认键、保留键回退），草稿要跟着回到
    // 落盘值，避免面板卡在“未保存”无法应用（#9881）。
    editShortcuts.value = normalizeShortcutSettings(settingsStore.editorSettings.shortcuts);
    // 全局超时同样会被落盘口径截断（连接 1~300、查询 0~3600），回填避免输入框残留越界值（#13233）。
    editGlobalConnectTimeoutSecs.value = settingsStore.editorSettings.globalConnectTimeoutSecs;
    editGlobalQueryTimeoutSecs.value = settingsStore.editorSettings.globalQueryTimeoutSecs;
  }
  if (pendingBackgroundImageCleanup) {
    const cleanupPath = pendingBackgroundImageCleanup;
    pendingBackgroundImageCleanup = null;
    void clearBackgroundImage(cleanupPath).catch(() => {});
  }
  const metadataCacheMaxMemoryMb = normalizeMetadataCacheMemoryMb(editMetadataCacheMaxMemoryMb.value);
  await settingsStore.updateDesktopSettings({
    show_tray_icon: editShowTrayIcon.value,
    linux_floating_frame_enabled: editLinuxFloatingFrameEnabled.value,
    quit_on_close: editQuitOnClose.value,
    close_action_prompted: desktopCloseBehaviorResetPending.value ? false : true,
    icon_theme: editIconTheme.value,
    debug_logging_enabled: editDebugLoggingEnabled.value,
    metadata_cache_max_memory_mb: metadataCacheMaxMemoryMb,
    duckdb_worker_process_isolation: editDuckDbWorkerProcessIsolation.value,
    duckdb_worker_max_processes: normalizeDuckDbWorkerMaxProcesses(editDuckDbWorkerMaxProcesses.value),
    sidebar_table_page_size: editSidebarTablePageSize.value,
  });
  editMetadataCacheMaxMemoryMb.value = settingsStore.desktopSettings.metadata_cache_max_memory_mb;
  // 同理：≤0 会被 normalizeDesktopSettings 回退默认值，回填草稿避免 hasChanges() 粘住
  // （与 #9881 快捷键 / #13233 超时同一类）。
  editSidebarTablePageSize.value = settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE;
  desktopCloseBehaviorResetPending.value = false;
  hasImportedSettingsPendingApply.value = false;
  if (sidebarObjectDisplayChanged) {
    await connectionStore.refreshAllTree();
  } else if (sidebarTablePageSizeChanged) {
    await connectionStore.refreshSidebarObjectPagination();
  }
}

function applySettingsErrorToast(error: unknown) {
  toast(t("settings.applyFailed", { error: error instanceof Error ? error.message : String(error) }), 5000);
}

// Shared apply entrypoint used by both "Apply" and "Apply & Close". Persists the
// current draft and reports failure explicitly instead of silently swallowing it
// (persistSettings() has several awaited persistence steps with no try/catch, so a
// rejected save used to leave "Apply" silent and made "Apply & Close" unclosable with
// no feedback). Returns whether persistence succeeded so the close path only proceeds
// once the settings are actually saved.
async function applySettingsForResult(): Promise<boolean> {
  try {
    await persistSettings();
    return true;
  } catch (error) {
    applySettingsErrorToast(error);
    return false;
  }
}

async function applySettings() {
  await applySettingsForResult();
}

async function applySettingsAndClose() {
  // With nothing staged there is nothing to persist, so the button only closes.
  // It used to be disabled in that state, which read as "the button does
  // nothing" (#13862).
  if (!hasChanges()) {
    closeSettings();
    return;
  }
  if (await applySettingsForResult()) {
    closeSettings();
  }
}

// Ctrl+S on the settings page behaves like the "Apply" button: persist the draft
// but stay open (the shortcut means "save", not "save and quit"). Mirrors the
// button's own disabled state so a key press cannot bypass an apply blocker, and
// never fires when there is nothing to persist.
async function applySettingsFromShortcut() {
  if (!hasChanges()) return;
  await applySettings();
}

async function restartDbxForDuckDbIsolation() {
  if (duckDbRestarting.value || hasApplyBlocker.value || isWeb) return;
  duckDbRestarting.value = true;
  try {
    await persistSettings();
    await relaunchApp();
  } catch (e: any) {
    toast(t("settings.restartDbxFailed", { error: e?.message || String(e) }), 5000);
  } finally {
    duckDbRestarting.value = false;
  }
}

function resetDefaultsForTab(tab: SettingsCategory) {
  // Restoring defaults exits any in-progress shortcut capture so the affected
  // rows return to their initial (non-editing) state instead of staying stuck
  // in edit mode (#9066). Cleared unconditionally because the edit state can
  // leak across tab switches (shortcuts/formatter tabs share the table).
  editingShortcutId.value = null;
  if (tab === "editor") {
    editFontFamily.value = DEFAULT_EDITOR_SETTINGS.fontFamily;
    editFontSize.value = DEFAULT_EDITOR_SETTINGS.fontSize;
    editExecuteMode.value = DEFAULT_EDITOR_SETTINGS.executeMode;
    editDefaultTransactionMode.value = DEFAULT_EDITOR_SETTINGS.defaultTransactionMode;
    editKeepExplicitTransactionInAutoCommit.value = DEFAULT_EDITOR_SETTINGS.keepExplicitTransactionInAutoCommit;
    editGlobalConnectTimeoutSecs.value = DEFAULT_EDITOR_SETTINGS.globalConnectTimeoutSecs;
    editGlobalQueryTimeoutSecs.value = DEFAULT_EDITOR_SETTINGS.globalQueryTimeoutSecs;
    editExecuteAllOnBlankLine.value = DEFAULT_EDITOR_SETTINGS.executeAllOnBlankLine;
    editShowExecutionTargetPicker.value = DEFAULT_EDITOR_SETTINGS.showExecutionTargetPicker;
    editShowStatementRunButtons.value = DEFAULT_EDITOR_SETTINGS.showStatementRunButtons;
    editLocateCursorOnGutterExecute.value = DEFAULT_EDITOR_SETTINGS.locateCursorOnGutterExecute;
    editShowLineNumbers.value = DEFAULT_EDITOR_SETTINGS.showLineNumbers;
    editShowCurrentStatementFrame.value = DEFAULT_EDITOR_SETTINGS.showCurrentStatementFrame;
    editShowInsertValueHints.value = DEFAULT_EDITOR_SETTINGS.showInsertValueHints;
    editShowConnectionGroupPath.value = DEFAULT_EDITOR_SETTINGS.showConnectionGroupPath;
    editAutoAliasTables.value = DEFAULT_EDITOR_SETTINGS.autoAliasTables;
    editQualifyColumnCompletions.value = DEFAULT_EDITOR_SETTINGS.qualifyColumnCompletions;
    editBatchColumnSelectionIncludeComments.value = DEFAULT_EDITOR_SETTINGS.batchColumnSelectionIncludeComments;
    editTableCompletionSchemaQualification.value = DEFAULT_EDITOR_SETTINGS.tableCompletionSchemaQualification;
    editInsertSpaceAfterCompletion.value = DEFAULT_EDITOR_SETTINGS.insertSpaceAfterCompletion;
    editSqlServerSpaceConfirmsCompletion.value = DEFAULT_EDITOR_SETTINGS.sqlServerSpaceConfirmsCompletion;
    editFunctionCompletionIncludeParams.value = DEFAULT_EDITOR_SETTINGS.functionCompletionIncludeParams;
    editSequenceCompletionEnabled.value = DEFAULT_EDITOR_SETTINGS.sequenceCompletionEnabled;
    editSortCompletionColumnsAlphabetically.value = DEFAULT_EDITOR_SETTINGS.sortCompletionColumnsAlphabetically;
    editSelectFirstCompletionOnOpen.value = DEFAULT_EDITOR_SETTINGS.selectFirstCompletionOnOpen;
    editCompletionAutoActivationDelayMs.value = DEFAULT_EDITOR_SETTINGS.completionAutoActivationDelayMs;
    editCompletionTriggerMode.value = DEFAULT_EDITOR_SETTINGS.completionTriggerMode;
    editCompletionMatchMode.value = DEFAULT_EDITOR_SETTINGS.completionMatchMode;
    editExcludedCompletionItems.value = DEFAULT_EDITOR_SETTINGS.excludedCompletionItems.join("\n");
    editWordWrap.value = DEFAULT_EDITOR_SETTINGS.wordWrap;
    editShowWhitespace.value = DEFAULT_EDITOR_SETTINGS.showWhitespace;
    editDdlOpenMode.value = DEFAULT_EDITOR_SETTINGS.ddlOpenMode;
    editVimModeEnabled.value = DEFAULT_EDITOR_SETTINGS.vimModeEnabled;
    editCaretBrowsingEnabled.value = DEFAULT_EDITOR_SETTINGS.caretBrowsingEnabled;
    editDoubleClickStringSelectionMode.value = DEFAULT_EDITOR_SETTINGS.doubleClickStringSelectionMode;
    editAutoCloseBrackets.value = DEFAULT_EDITOR_SETTINGS.autoCloseBrackets;
    editRestoreSqlFromSourcePasteEnabled.value = DEFAULT_EDITOR_SETTINGS.restoreSqlFromSourcePasteEnabled;
    editSqlSemanticDiagnosticsMode.value = DEFAULT_EDITOR_SETTINGS.sqlSemanticDiagnosticsMode;
    editSqlSemanticDiagnosticsEnabled.value = DEFAULT_EDITOR_SETTINGS.sqlSemanticDiagnosticsEnabled;
    editConfirmDangerousSqlExecution.value = DEFAULT_EDITOR_SETTINGS.confirmDangerousSqlExecution;
    editContinueOnErrorOnBatch.value = DEFAULT_EDITOR_SETTINGS.continueOnErrorOnBatch;
    editConfirmUnsavedSqlClose.value = DEFAULT_EDITOR_SETTINGS.confirmUnsavedSqlClose;
    editAppCloseUnsavedTabsMode.value = DEFAULT_EDITOR_SETTINGS.appCloseUnsavedTabsMode;
    editSavedSqlOpenTargetMode.value = DEFAULT_EDITOR_SETTINGS.savedSqlOpenTargetMode;
    editAiSqlApplyTargetMode.value = DEFAULT_EDITOR_SETTINGS.aiSqlApplyTargetMode;
    editShowTableDdlHoverPreview.value = DEFAULT_EDITOR_SETTINGS.showTableDdlHoverPreview;
    editTableHoverLookupMode.value = DEFAULT_EDITOR_SETTINGS.tableHoverLookupMode;
    editExternalSqlEditorMaxMb.value = DEFAULT_EDITOR_SETTINGS.externalSqlEditorMaxMb;
    editClickTableNavigationTarget.value = DEFAULT_EDITOR_SETTINGS.clickTableNavigationTarget;
    editSqlVariableSubstitutionEnabled.value = DEFAULT_EDITOR_SETTINGS.sqlVariableSubstitutionEnabled;
    editSqlVariableSyntaxOverrides.value = normalizeSqlVariableSyntaxOverrides(DEFAULT_EDITOR_SETTINGS.sqlVariableSyntaxOverrides);
  } else if (tab === "formatter") {
    editSqlFormatter.value = normalizeSqlFormatterSettings(DEFAULT_EDITOR_SETTINGS.sqlFormatter);
    sqlFormatterConfigValid.value = true;
  } else if (tab === "appearance") {
    editToolbarItems.value = { ...DEFAULT_EDITOR_SETTINGS.toolbarItems };
    editToolbarItemOrder.value = [...DEFAULT_EDITOR_SETTINGS.toolbarItemOrder];
    editTableFontFamily.value = DEFAULT_EDITOR_SETTINGS.tableFontFamily;
    editUiFontFamily.value = DEFAULT_EDITOR_SETTINGS.uiFontFamily;
    editUiScale.value = DEFAULT_EDITOR_SETTINGS.uiScale;
    editFontSmoothing.value = DEFAULT_EDITOR_SETTINGS.fontSmoothing;
    editTheme.value = DEFAULT_EDITOR_SETTINGS.theme;
    editCustomThemes.value = [...DEFAULT_EDITOR_SETTINGS.customThemes];
    editActiveCustomThemeId.value = DEFAULT_EDITOR_SETTINGS.activeCustomThemeId;
    editWelcomePageMode.value = DEFAULT_EDITOR_SETTINGS.welcomePageMode;
    editSidebarConnectionIconStyle.value = DEFAULT_EDITOR_SETTINGS.sidebarConnectionIconStyle;
    editAppLayout.value = DEFAULT_EDITOR_SETTINGS.appLayout;
    editWebLogoPosition.value = DEFAULT_EDITOR_SETTINGS.webLogoPosition;
    editTabLayout.value = DEFAULT_EDITOR_SETTINGS.tabLayout;
    editTabWrapMaxRows.value = DEFAULT_EDITOR_SETTINGS.tabWrapMaxRows;
    editCrossWindowTabDragPreviewEnabled.value = DEFAULT_EDITOR_SETTINGS.crossWindowTabDragPreviewEnabled;
    editTabPlacement.value = DEFAULT_EDITOR_SETTINGS.tabPlacement;
    editColorizeConnectionTabs.value = DEFAULT_EDITOR_SETTINGS.colorizeConnectionTabs;
    editColorizeConnectionTabsScope.value = DEFAULT_EDITOR_SETTINGS.colorizeConnectionTabsScope;
    editTabGroupMode.value = DEFAULT_EDITOR_SETTINGS.tabGroupMode;
    editTabSortMode.value = DEFAULT_EDITOR_SETTINGS.tabSortMode;
    editTabMaxWidth.value = DEFAULT_EDITOR_SETTINGS.tabMaxWidth;
    editTabDoubleClickAction.value = DEFAULT_EDITOR_SETTINGS.tabDoubleClickAction;
    editTabGroupRows.value = DEFAULT_EDITOR_SETTINGS.tabGroupRows;
    editShowTrayIcon.value = DEFAULT_DESKTOP_SETTINGS.show_tray_icon;
    editLinuxFloatingFrameEnabled.value = DEFAULT_DESKTOP_SETTINGS.linux_floating_frame_enabled ?? true;
    editQuitOnClose.value = DEFAULT_DESKTOP_SETTINGS.quit_on_close;
    desktopCloseBehaviorResetPending.value = true;
    editIconTheme.value = DEFAULT_DESKTOP_SETTINGS.icon_theme;
    editDebugLoggingEnabled.value = DEFAULT_DESKTOP_SETTINGS.debug_logging_enabled;
    editMetadataCacheMaxMemoryMb.value = DEFAULT_DESKTOP_SETTINGS.metadata_cache_max_memory_mb;
  } else if (tab === "navigation") {
    editSidebarTablePageSize.value = DEFAULT_SIDEBAR_TABLE_PAGE_SIZE;
    editSidebarActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarActivation;
    editSidebarColumnDoubleClickAction.value = DEFAULT_EDITOR_SETTINGS.sidebarColumnDoubleClickAction;
    editSidebarObjectDisplay.value = DEFAULT_EDITOR_SETTINGS.sidebarObjectDisplay;
    editSidebarSimpleHideIndexes.value = DEFAULT_EDITOR_SETTINGS.sidebarSimpleHideIndexes;
    editRoutineSourceOpenMode.value = DEFAULT_EDITOR_SETTINGS.routineSourceOpenMode;
    editSidebarTableSearchEnabled.value = DEFAULT_EDITOR_SETTINGS.sidebarTableSearchEnabled;
    editSidebarSearchOpenedDatabasesOnly.value = DEFAULT_EDITOR_SETTINGS.sidebarSearchOpenedDatabasesOnly;
    editAutoSelectActiveSidebarNode.value = DEFAULT_EDITOR_SETTINGS.autoSelectActiveSidebarNode;
    editSidebarPinDefaultDatabase.value = DEFAULT_EDITOR_SETTINGS.sidebarPinDefaultDatabase;
    editSidebarBrowseObjectsOnDatabaseActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarBrowseObjectsOnDatabaseActivation;
    editSidebarAutoExpandOnDatabaseActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarAutoExpandOnDatabaseActivation;
    editSidebarTableClickNavigation.value = DEFAULT_EDITOR_SETTINGS.sidebarTableClickNavigation;
    editOpenTabsRestoreMode.value = DEFAULT_EDITOR_SETTINGS.openTabsRestoreMode;
    editAutoReloadRestoredDataTabsOnOpen.value = DEFAULT_EDITOR_SETTINGS.autoReloadRestoredDataTabsOnOpen;
    editDisconnectTabHandlingMode.value = DEFAULT_EDITOR_SETTINGS.disconnectTabHandlingMode;
    editDeleteConnectionTabHandlingMode.value = DEFAULT_EDITOR_SETTINGS.deleteConnectionTabHandlingMode;
    editRememberConnectionDatabaseOnDelete.value = DEFAULT_EDITOR_SETTINGS.rememberConnectionDatabaseOnDelete;
    editDeepLinkConnectionConfirmMode.value = DEFAULT_EDITOR_SETTINGS.deepLinkConnectionConfirmMode;
    editDuplicateTabTitleMode.value = DEFAULT_EDITOR_SETTINGS.duplicateTabTitleMode;
    editDataTabReuseMode.value = DEFAULT_EDITOR_SETTINGS.dataTabReuseMode;
    editOpenDataTabsNextToActive.value = DEFAULT_EDITOR_SETTINGS.openDataTabsNextToActive;
    editOpenTablesInDetachedWindow.value = DEFAULT_EDITOR_SETTINGS.openTablesInDetachedWindow;
    editPrefillNewQueryWithSelect.value = DEFAULT_EDITOR_SETTINGS.prefillNewQueryWithSelect;
    editOpenQueryOnConnectionOpen.value = DEFAULT_EDITOR_SETTINGS.openQueryOnConnectionOpen;
    editGenerateSqlIncludeDatabaseName.value = DEFAULT_EDITOR_SETTINGS.generateSqlIncludeDatabaseName;
    editGenerateSqlQuoteIdentifiers.value = DEFAULT_EDITOR_SETTINGS.generateSqlQuoteIdentifiers;
    editFormatSqlOnSqlFileSave.value = DEFAULT_EDITOR_SETTINGS.formatSqlOnSqlFileSave;
    editClickTableNavigationTarget.value = DEFAULT_EDITOR_SETTINGS.clickTableNavigationTarget;
    editObjectBrowserAutoOpenDetailPanel.value = DEFAULT_EDITOR_SETTINGS.objectBrowserAutoOpenDetailPanel;
    editSidebarObjectInfoMode.value = DEFAULT_EDITOR_SETTINGS.sidebarObjectInfoMode;
    editSidebarAllowHorizontalScroll.value = DEFAULT_EDITOR_SETTINGS.sidebarAllowHorizontalScroll;
    editSidebarShowConnectionEndpoints.value = DEFAULT_EDITOR_SETTINGS.sidebarShowConnectionEndpoints;
    editSidebarHoverEnabled.value = DEFAULT_EDITOR_SETTINGS.sidebarHoverEnabled;
    editSidebarHoverDelay.value = DEFAULT_EDITOR_SETTINGS.sidebarHoverDelay;
    editSidebarShowTooltips.value = DEFAULT_EDITOR_SETTINGS.sidebarShowTooltips;
    editSidebarIndent.value = DEFAULT_EDITOR_SETTINGS.sidebarIndent;
    editSidebarFontSize.value = DEFAULT_EDITOR_SETTINGS.sidebarFontSize;
    editSidebarDensity.value = DEFAULT_EDITOR_SETTINGS.sidebarDensity;
    editSidebarHiddenTablePrefixes.value = DEFAULT_EDITOR_SETTINGS.sidebarHiddenTablePrefixes.join("\n");
    editSidebarCopyTableNameSeparator.value = DEFAULT_EDITOR_SETTINGS.sidebarCopyTableNameSeparator;
    editSidebarCopyTableNameIncludeSchema.value = DEFAULT_EDITOR_SETTINGS.sidebarCopyTableNameIncludeSchema;
  } else if (tab === "data") {
    historyRetention.reset();
    editShowColumnCommentsInHeader.value = DEFAULT_EDITOR_SETTINGS.showColumnCommentsInHeader;
    editDataGridColumnCommentsInInfoArea.value = DEFAULT_EDITOR_SETTINGS.dataGridColumnCommentsInInfoArea;
    editShowColumnTypesInHeader.value = DEFAULT_EDITOR_SETTINGS.showColumnTypesInHeader;
    editShowColumnHeaderTooltips.value = DEFAULT_EDITOR_SETTINGS.showColumnHeaderTooltips;
    editShowResultSourceDatabase.value = DEFAULT_EDITOR_SETTINGS.showResultSourceDatabase;
    editResultTabNamingMode.value = DEFAULT_EDITOR_SETTINGS.resultTabNamingMode;
    editResultTabPreferComments.value = DEFAULT_EDITOR_SETTINGS.resultTabPreferComments;
    editDataGridShowTransposeFieldMetadata.value = DEFAULT_EDITOR_SETTINGS.dataGridShowTransposeFieldMetadata;
    editDataGridTransposeMetadataInInfoColumn.value = DEFAULT_EDITOR_SETTINGS.dataGridTransposeMetadataInInfoColumn;
    editColorizeDataGridCellTypes.value = DEFAULT_EDITOR_SETTINGS.colorizeDataGridCellTypes;
    // Back to the built-in palette, but keep the user's saved schemes available.
    editActiveDataGridTypeColorSchemeId.value = DEFAULT_EDITOR_SETTINGS.activeDataGridTypeColorSchemeId;
    editShowIndexIndicatorsInHeader.value = DEFAULT_EDITOR_SETTINGS.showIndexIndicatorsInHeader;
    editCompactColumnHeaderActions.value = DEFAULT_EDITOR_SETTINGS.compactColumnHeaderActions;
    editDataGridQuickEntry.value = DEFAULT_EDITOR_SETTINGS.dataGridQuickEntry;
    editDataGridFilterEditorView.value = DEFAULT_EDITOR_SETTINGS.dataGridFilterEditorView;
    editDataGridToolbarLayout.value = DEFAULT_EDITOR_SETTINGS.dataGridToolbarLayout;
    editDataGridKeepFilterEditorExpanded.value = DEFAULT_EDITOR_SETTINGS.dataGridKeepFilterEditorExpanded;
    editDataGridOrderByVisible.value = DEFAULT_EDITOR_SETTINGS.dataGridOrderByVisible;
    editDataGridWhereRatio.value = DEFAULT_EDITOR_SETTINGS.dataGridWhereRatio;
    editDataGridTextFilterPanelHeight.value = DEFAULT_EDITOR_SETTINGS.dataGridTextFilterPanelHeight;
    editDefaultAutoKeepResults.value = DEFAULT_EDITOR_SETTINGS.defaultAutoKeepResults;
    editPinResultTabOnClick.value = DEFAULT_EDITOR_SETTINGS.pinResultTabOnClick;
    editMultiStatementDefaultView.value = DEFAULT_EDITOR_SETTINGS.multiStatementDefaultView;
    editDefaultExplainView.value = DEFAULT_EDITOR_SETTINGS.defaultExplainView;
    editDataGridAutoTransposeSingleRow.value = DEFAULT_EDITOR_SETTINGS.dataGridAutoTransposeSingleRow;
    editDataGridCellDetailButtonVisible.value = DEFAULT_EDITOR_SETTINGS.dataGridCellDetailButtonVisible;
    editDataGridCellDetailDialogDefault.value = DEFAULT_EDITOR_SETTINGS.dataGridCellDetailDialogDefault;
    editDataGridCrosshairHighlight.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairHighlight;
    editDataGridCrosshairRowBg.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairRowBg;
    editDataGridCrosshairColBg.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairColBg;
    editDataGridStripedRows.value = DEFAULT_EDITOR_SETTINGS.dataGridStripedRows;
    editDataGridZebraRowBg.value = DEFAULT_EDITOR_SETTINGS.dataGridZebraRowBg;
    editFlatteningMultiLineText.value = DEFAULT_EDITOR_SETTINGS.flatteningMultiLineText;
    editDataGridShowWhitespace.value = DEFAULT_EDITOR_SETTINGS.dataGridShowWhitespace;
    editModelGenerationTemplates.value = DEFAULT_EDITOR_SETTINGS.modelGenerationTemplates.map((template) => ({ ...template }));
    editPageSize.value = DEFAULT_EDITOR_SETTINGS.pageSize;
    editTableOpenPageSize.value = DEFAULT_EDITOR_SETTINGS.tableOpenPageSize;
    editTableOpenSortMode.value = DEFAULT_EDITOR_SETTINGS.tableOpenSortMode;
    editTableDatabaseSortDirection.value = DEFAULT_EDITOR_SETTINGS.tableDatabaseSortDirection;
    editTableLocalSortDirection.value = DEFAULT_EDITOR_SETTINGS.tableLocalSortDirection;
    editQueryResultMaxRowsEnabled.value = DEFAULT_EDITOR_SETTINGS.queryResultMaxRowsEnabled;
    editQueryResultMaxRows.value = DEFAULT_EDITOR_SETTINGS.queryResultMaxRows;
    editInfiniteScroll.value = DEFAULT_EDITOR_SETTINGS.infiniteScroll;
    editRegexMaxMatchCount.value = DEFAULT_EDITOR_SETTINGS.regexMaxMatchCount;
    editAutoCalculateTotalRows.value = DEFAULT_EDITOR_SETTINGS.autoCalculateTotalRows;
    editDuckDbWorkerProcessIsolation.value = DEFAULT_DESKTOP_SETTINGS.duckdb_worker_process_isolation;
    editDuckDbWorkerMaxProcesses.value = DEFAULT_DESKTOP_SETTINGS.duckdb_worker_max_processes;
    editTableColumnTemplateRows.value = tableColumnTemplateRowsFromSettings(DEFAULT_EDITOR_SETTINGS.tableColumnTemplateFields);
    editRedisKeyTemplates.value = normalizeRedisKeyTemplates(DEFAULT_EDITOR_SETTINGS.redisKeyTemplates).join("\n");
    editRedisDatabaseDisplayLimit.value = DEFAULT_EDITOR_SETTINGS.redisDatabaseDisplayLimit;
    editExportBatchSize.value = DEFAULT_EDITOR_SETTINGS.exportBatchSize;
    editPreferredExportPath.value = DEFAULT_EDITOR_SETTINGS.preferredExportPath;
    editDamengClientBinDir.value = DEFAULT_EDITOR_SETTINGS.damengClientBinDir;
    editAutoOpenExportFolder.value = DEFAULT_EDITOR_SETTINGS.autoOpenExportFolder;
    editApplyColumnFormattersOnExport.value = DEFAULT_EDITOR_SETTINGS.applyColumnFormattersOnExport;
    editCsvWithoutBom.value = DEFAULT_EDITOR_SETTINGS.csvWithoutBom;
    editCsvQuoteMode.value = DEFAULT_EDITOR_SETTINGS.csvQuoteMode;
    editCsvNullMode.value = DEFAULT_EDITOR_SETTINGS.csvNullMode;
    editQueryResultExportFileNameSource.value = DEFAULT_EDITOR_SETTINGS.queryResultExportFileNameSource;
    editGlobalNumberGrouping.value = DEFAULT_EDITOR_SETTINGS.globalNumberGrouping;
    editGlobalDateTimeDisplayFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeDisplayFormat;
    editGlobalDateTimeExportFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeExportFormat;
    editGlobalDateTimeImportFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeImportFormat;
    editExportRowLimitEnabled.value = DEFAULT_EDITOR_SETTINGS.exportRowLimitEnabled;
    editExportRowLimit.value = DEFAULT_EDITOR_SETTINGS.exportRowLimit;
    editQueryExportKeysetOptimizationEnabled.value = DEFAULT_EDITOR_SETTINGS.queryExportKeysetOptimizationEnabled;
  } else if (tab === "shortcuts") {
    editShortcuts.value = normalizeShortcutSettings(DEFAULT_EDITOR_SETTINGS.shortcuts);
  } else if (tab === "snippets") {
    editSnippets.value = DEFAULT_SQL_SNIPPETS.map((s) => ({ ...s }));
    editSnippetTriggerKey.value = DEFAULT_EDITOR_SETTINGS.snippetTriggerKey;
  } else if (tab === "updates") {
    editAutoUpdateApp.value = DEFAULT_EDITOR_SETTINGS.autoUpdateApp;
    editAutoUpdateDrivers.value = DEFAULT_EDITOR_SETTINGS.autoUpdateDrivers;
    editAutoUpdateJdbc.value = DEFAULT_EDITOR_SETTINGS.autoUpdateJdbc;
    editAutoUpdateMcp.value = DEFAULT_EDITOR_SETTINGS.autoUpdateMcp;
    editAutoUpdatePlugins.value = DEFAULT_EDITOR_SETTINGS.autoUpdatePlugins;
    editUpdateDownloadSource.value = DEFAULT_EDITOR_SETTINGS.updateDownloadSource;
    editUpdateChannel.value = DEFAULT_EDITOR_SETTINGS.updateChannel;
  }
}

function resetAllDefaults() {
  historyRetention.reset();
  // Same contract as resetDefaultsForTab: a full reset also exits any
  // in-progress shortcut capture (#9066).
  editingShortcutId.value = null;
  editFontFamily.value = DEFAULT_EDITOR_SETTINGS.fontFamily;
  editFontSize.value = DEFAULT_EDITOR_SETTINGS.fontSize;
  editTableFontFamily.value = DEFAULT_EDITOR_SETTINGS.tableFontFamily;
  editUiFontFamily.value = DEFAULT_EDITOR_SETTINGS.uiFontFamily;
  editUiScale.value = DEFAULT_EDITOR_SETTINGS.uiScale;
  editFontSmoothing.value = DEFAULT_EDITOR_SETTINGS.fontSmoothing;
  editTheme.value = DEFAULT_EDITOR_SETTINGS.theme;
  editCustomThemes.value = [...DEFAULT_EDITOR_SETTINGS.customThemes];
  editActiveCustomThemeId.value = DEFAULT_EDITOR_SETTINGS.activeCustomThemeId;
  editExecuteMode.value = DEFAULT_EDITOR_SETTINGS.executeMode;
  editDefaultTransactionMode.value = DEFAULT_EDITOR_SETTINGS.defaultTransactionMode;
  editKeepExplicitTransactionInAutoCommit.value = DEFAULT_EDITOR_SETTINGS.keepExplicitTransactionInAutoCommit;
  editGlobalConnectTimeoutSecs.value = DEFAULT_EDITOR_SETTINGS.globalConnectTimeoutSecs;
  editGlobalQueryTimeoutSecs.value = DEFAULT_EDITOR_SETTINGS.globalQueryTimeoutSecs;
  editExecuteAllOnBlankLine.value = DEFAULT_EDITOR_SETTINGS.executeAllOnBlankLine;
  editShowExecutionTargetPicker.value = DEFAULT_EDITOR_SETTINGS.showExecutionTargetPicker;
  editShowStatementRunButtons.value = DEFAULT_EDITOR_SETTINGS.showStatementRunButtons;
  editLocateCursorOnGutterExecute.value = DEFAULT_EDITOR_SETTINGS.locateCursorOnGutterExecute;
  editShowLineNumbers.value = DEFAULT_EDITOR_SETTINGS.showLineNumbers;
  editShowCurrentStatementFrame.value = DEFAULT_EDITOR_SETTINGS.showCurrentStatementFrame;
  editShowInsertValueHints.value = DEFAULT_EDITOR_SETTINGS.showInsertValueHints;
  editShowConnectionGroupPath.value = DEFAULT_EDITOR_SETTINGS.showConnectionGroupPath;
  editAutoAliasTables.value = DEFAULT_EDITOR_SETTINGS.autoAliasTables;
  editQualifyColumnCompletions.value = DEFAULT_EDITOR_SETTINGS.qualifyColumnCompletions;
  editBatchColumnSelectionIncludeComments.value = DEFAULT_EDITOR_SETTINGS.batchColumnSelectionIncludeComments;
  editTableCompletionSchemaQualification.value = DEFAULT_EDITOR_SETTINGS.tableCompletionSchemaQualification;
  editInsertSpaceAfterCompletion.value = DEFAULT_EDITOR_SETTINGS.insertSpaceAfterCompletion;
  editSqlServerSpaceConfirmsCompletion.value = DEFAULT_EDITOR_SETTINGS.sqlServerSpaceConfirmsCompletion;
  editFunctionCompletionIncludeParams.value = DEFAULT_EDITOR_SETTINGS.functionCompletionIncludeParams;
  editSequenceCompletionEnabled.value = DEFAULT_EDITOR_SETTINGS.sequenceCompletionEnabled;
  editSortCompletionColumnsAlphabetically.value = DEFAULT_EDITOR_SETTINGS.sortCompletionColumnsAlphabetically;
  editSelectFirstCompletionOnOpen.value = DEFAULT_EDITOR_SETTINGS.selectFirstCompletionOnOpen;
  editCompletionAutoActivationDelayMs.value = DEFAULT_EDITOR_SETTINGS.completionAutoActivationDelayMs;
  editCompletionMatchMode.value = DEFAULT_EDITOR_SETTINGS.completionMatchMode;
  editWordWrap.value = DEFAULT_EDITOR_SETTINGS.wordWrap;
  editShowWhitespace.value = DEFAULT_EDITOR_SETTINGS.showWhitespace;
  editDdlOpenMode.value = DEFAULT_EDITOR_SETTINGS.ddlOpenMode;
  editVimModeEnabled.value = DEFAULT_EDITOR_SETTINGS.vimModeEnabled;
  editCaretBrowsingEnabled.value = DEFAULT_EDITOR_SETTINGS.caretBrowsingEnabled;
  editDoubleClickStringSelectionMode.value = DEFAULT_EDITOR_SETTINGS.doubleClickStringSelectionMode;
  editAutoCloseBrackets.value = DEFAULT_EDITOR_SETTINGS.autoCloseBrackets;
  editRestoreSqlFromSourcePasteEnabled.value = DEFAULT_EDITOR_SETTINGS.restoreSqlFromSourcePasteEnabled;
  editSqlSemanticDiagnosticsMode.value = DEFAULT_EDITOR_SETTINGS.sqlSemanticDiagnosticsMode;
  editSqlSemanticDiagnosticsEnabled.value = DEFAULT_EDITOR_SETTINGS.sqlSemanticDiagnosticsEnabled;
  editConfirmDangerousSqlExecution.value = DEFAULT_EDITOR_SETTINGS.confirmDangerousSqlExecution;
  editConfirmUnsavedSqlClose.value = DEFAULT_EDITOR_SETTINGS.confirmUnsavedSqlClose;
  editAppCloseUnsavedTabsMode.value = DEFAULT_EDITOR_SETTINGS.appCloseUnsavedTabsMode;
  editSavedSqlOpenTargetMode.value = DEFAULT_EDITOR_SETTINGS.savedSqlOpenTargetMode;
  editAiSqlApplyTargetMode.value = DEFAULT_EDITOR_SETTINGS.aiSqlApplyTargetMode;
  editSqlVariableSubstitutionEnabled.value = DEFAULT_EDITOR_SETTINGS.sqlVariableSubstitutionEnabled;
  editSqlVariableSyntaxOverrides.value = normalizeSqlVariableSyntaxOverrides(DEFAULT_EDITOR_SETTINGS.sqlVariableSyntaxOverrides);
  editWelcomePageMode.value = DEFAULT_EDITOR_SETTINGS.welcomePageMode;
  editAppLayout.value = DEFAULT_EDITOR_SETTINGS.appLayout;
  editWebLogoPosition.value = DEFAULT_EDITOR_SETTINGS.webLogoPosition;
  editShowTrayIcon.value = DEFAULT_DESKTOP_SETTINGS.show_tray_icon;
  editLinuxFloatingFrameEnabled.value = DEFAULT_DESKTOP_SETTINGS.linux_floating_frame_enabled ?? true;
  editQuitOnClose.value = DEFAULT_DESKTOP_SETTINGS.quit_on_close;
  desktopCloseBehaviorResetPending.value = true;
  editIconTheme.value = DEFAULT_DESKTOP_SETTINGS.icon_theme;
  editDebugLoggingEnabled.value = DEFAULT_DESKTOP_SETTINGS.debug_logging_enabled;
  editMetadataCacheMaxMemoryMb.value = DEFAULT_DESKTOP_SETTINGS.metadata_cache_max_memory_mb;
  editDuckDbWorkerProcessIsolation.value = DEFAULT_DESKTOP_SETTINGS.duckdb_worker_process_isolation;
  editDuckDbWorkerMaxProcesses.value = DEFAULT_DESKTOP_SETTINGS.duckdb_worker_max_processes;
  editSidebarTablePageSize.value = DEFAULT_SIDEBAR_TABLE_PAGE_SIZE;
  editShowColumnCommentsInHeader.value = DEFAULT_EDITOR_SETTINGS.showColumnCommentsInHeader;
  editDataGridColumnCommentsInInfoArea.value = DEFAULT_EDITOR_SETTINGS.dataGridColumnCommentsInInfoArea;
  editShowColumnTypesInHeader.value = DEFAULT_EDITOR_SETTINGS.showColumnTypesInHeader;
  editShowColumnHeaderTooltips.value = DEFAULT_EDITOR_SETTINGS.showColumnHeaderTooltips;
  editDataGridShowTransposeFieldMetadata.value = DEFAULT_EDITOR_SETTINGS.dataGridShowTransposeFieldMetadata;
  editDataGridTransposeMetadataInInfoColumn.value = DEFAULT_EDITOR_SETTINGS.dataGridTransposeMetadataInInfoColumn;
  editColorizeDataGridCellTypes.value = DEFAULT_EDITOR_SETTINGS.colorizeDataGridCellTypes;
  // Reset the selection only; saved schemes survive a full settings reset.
  editActiveDataGridTypeColorSchemeId.value = DEFAULT_EDITOR_SETTINGS.activeDataGridTypeColorSchemeId;
  editShowIndexIndicatorsInHeader.value = DEFAULT_EDITOR_SETTINGS.showIndexIndicatorsInHeader;
  editCompactColumnHeaderActions.value = DEFAULT_EDITOR_SETTINGS.compactColumnHeaderActions;
  editDataGridQuickEntry.value = DEFAULT_EDITOR_SETTINGS.dataGridQuickEntry;
  editDataGridFilterEditorView.value = DEFAULT_EDITOR_SETTINGS.dataGridFilterEditorView;
  editDataGridToolbarLayout.value = DEFAULT_EDITOR_SETTINGS.dataGridToolbarLayout;
  editDataGridKeepFilterEditorExpanded.value = DEFAULT_EDITOR_SETTINGS.dataGridKeepFilterEditorExpanded;
  editDataGridOrderByVisible.value = DEFAULT_EDITOR_SETTINGS.dataGridOrderByVisible;
  editDataGridWhereRatio.value = DEFAULT_EDITOR_SETTINGS.dataGridWhereRatio;
  editDataGridTextFilterPanelHeight.value = DEFAULT_EDITOR_SETTINGS.dataGridTextFilterPanelHeight;
  editDefaultAutoKeepResults.value = DEFAULT_EDITOR_SETTINGS.defaultAutoKeepResults;
  editPinResultTabOnClick.value = DEFAULT_EDITOR_SETTINGS.pinResultTabOnClick;
  editMultiStatementDefaultView.value = DEFAULT_EDITOR_SETTINGS.multiStatementDefaultView;
  editDefaultExplainView.value = DEFAULT_EDITOR_SETTINGS.defaultExplainView;
  editDataGridAutoTransposeSingleRow.value = DEFAULT_EDITOR_SETTINGS.dataGridAutoTransposeSingleRow;
  editDataGridCellDetailButtonVisible.value = DEFAULT_EDITOR_SETTINGS.dataGridCellDetailButtonVisible;
  editDataGridCellDetailDialogDefault.value = DEFAULT_EDITOR_SETTINGS.dataGridCellDetailDialogDefault;
  editDataGridCrosshairHighlight.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairHighlight;
  editDataGridCrosshairRowBg.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairRowBg;
  editDataGridCrosshairColBg.value = DEFAULT_EDITOR_SETTINGS.dataGridCrosshairColBg;
  editDataGridStripedRows.value = DEFAULT_EDITOR_SETTINGS.dataGridStripedRows;
  editDataGridZebraRowBg.value = DEFAULT_EDITOR_SETTINGS.dataGridZebraRowBg;
  editFlatteningMultiLineText.value = DEFAULT_EDITOR_SETTINGS.flatteningMultiLineText;
  editDataGridShowWhitespace.value = DEFAULT_EDITOR_SETTINGS.dataGridShowWhitespace;
  editModelGenerationTemplates.value = DEFAULT_EDITOR_SETTINGS.modelGenerationTemplates.map((template) => ({ ...template }));
  editPageSize.value = DEFAULT_EDITOR_SETTINGS.pageSize;
  editTableOpenPageSize.value = DEFAULT_EDITOR_SETTINGS.tableOpenPageSize;
  editTableOpenSortMode.value = DEFAULT_EDITOR_SETTINGS.tableOpenSortMode;
  editTableDatabaseSortDirection.value = DEFAULT_EDITOR_SETTINGS.tableDatabaseSortDirection;
  editTableLocalSortDirection.value = DEFAULT_EDITOR_SETTINGS.tableLocalSortDirection;
  editQueryResultMaxRowsEnabled.value = DEFAULT_EDITOR_SETTINGS.queryResultMaxRowsEnabled;
  editQueryResultMaxRows.value = DEFAULT_EDITOR_SETTINGS.queryResultMaxRows;
  editExternalSqlEditorMaxMb.value = DEFAULT_EDITOR_SETTINGS.externalSqlEditorMaxMb;
  editInfiniteScroll.value = DEFAULT_EDITOR_SETTINGS.infiniteScroll;
  editRegexMaxMatchCount.value = DEFAULT_EDITOR_SETTINGS.regexMaxMatchCount;
  editAutoCalculateTotalRows.value = DEFAULT_EDITOR_SETTINGS.autoCalculateTotalRows;
  editTableColumnTemplateRows.value = tableColumnTemplateRowsFromSettings(DEFAULT_EDITOR_SETTINGS.tableColumnTemplateFields);
  editShortcuts.value = normalizeShortcutSettings(DEFAULT_EDITOR_SETTINGS.shortcuts);
  editSqlFormatter.value = normalizeSqlFormatterSettings(DEFAULT_EDITOR_SETTINGS.sqlFormatter);
  sqlFormatterConfigValid.value = true;
  editSidebarActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarActivation;
  editSidebarColumnDoubleClickAction.value = DEFAULT_EDITOR_SETTINGS.sidebarColumnDoubleClickAction;
  editSidebarObjectDisplay.value = DEFAULT_EDITOR_SETTINGS.sidebarObjectDisplay;
  editSidebarSimpleHideIndexes.value = DEFAULT_EDITOR_SETTINGS.sidebarSimpleHideIndexes;
  editRoutineSourceOpenMode.value = DEFAULT_EDITOR_SETTINGS.routineSourceOpenMode;
  editSidebarTableSearchEnabled.value = DEFAULT_EDITOR_SETTINGS.sidebarTableSearchEnabled;
  editSidebarSearchOpenedDatabasesOnly.value = DEFAULT_EDITOR_SETTINGS.sidebarSearchOpenedDatabasesOnly;
  editAutoSelectActiveSidebarNode.value = DEFAULT_EDITOR_SETTINGS.autoSelectActiveSidebarNode;
  editSidebarPinDefaultDatabase.value = DEFAULT_EDITOR_SETTINGS.sidebarPinDefaultDatabase;
  editSidebarBrowseObjectsOnDatabaseActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarBrowseObjectsOnDatabaseActivation;
  editSidebarAutoExpandOnDatabaseActivation.value = DEFAULT_EDITOR_SETTINGS.sidebarAutoExpandOnDatabaseActivation;
  editSidebarTableClickNavigation.value = DEFAULT_EDITOR_SETTINGS.sidebarTableClickNavigation;
  editOpenTabsRestoreMode.value = DEFAULT_EDITOR_SETTINGS.openTabsRestoreMode;
  editAutoReloadRestoredDataTabsOnOpen.value = DEFAULT_EDITOR_SETTINGS.autoReloadRestoredDataTabsOnOpen;
  editDisconnectTabHandlingMode.value = DEFAULT_EDITOR_SETTINGS.disconnectTabHandlingMode;
  editDeleteConnectionTabHandlingMode.value = DEFAULT_EDITOR_SETTINGS.deleteConnectionTabHandlingMode;
  editRememberConnectionDatabaseOnDelete.value = DEFAULT_EDITOR_SETTINGS.rememberConnectionDatabaseOnDelete;
  editDeepLinkConnectionConfirmMode.value = DEFAULT_EDITOR_SETTINGS.deepLinkConnectionConfirmMode;
  editDuplicateTabTitleMode.value = DEFAULT_EDITOR_SETTINGS.duplicateTabTitleMode;
  editDataTabReuseMode.value = DEFAULT_EDITOR_SETTINGS.dataTabReuseMode;
  editOpenDataTabsNextToActive.value = DEFAULT_EDITOR_SETTINGS.openDataTabsNextToActive;
  editOpenTablesInDetachedWindow.value = DEFAULT_EDITOR_SETTINGS.openTablesInDetachedWindow;
  editPrefillNewQueryWithSelect.value = DEFAULT_EDITOR_SETTINGS.prefillNewQueryWithSelect;
  editOpenQueryOnConnectionOpen.value = DEFAULT_EDITOR_SETTINGS.openQueryOnConnectionOpen;
  editGenerateSqlIncludeDatabaseName.value = DEFAULT_EDITOR_SETTINGS.generateSqlIncludeDatabaseName;
  editGenerateSqlQuoteIdentifiers.value = DEFAULT_EDITOR_SETTINGS.generateSqlQuoteIdentifiers;
  editFormatSqlOnSqlFileSave.value = DEFAULT_EDITOR_SETTINGS.formatSqlOnSqlFileSave;
  editShowTableDdlHoverPreview.value = DEFAULT_EDITOR_SETTINGS.showTableDdlHoverPreview;
  editTableHoverLookupMode.value = DEFAULT_EDITOR_SETTINGS.tableHoverLookupMode;
  editAutoUpdateApp.value = DEFAULT_EDITOR_SETTINGS.autoUpdateApp;
  editAutoUpdateDrivers.value = DEFAULT_EDITOR_SETTINGS.autoUpdateDrivers;
  editAutoUpdateJdbc.value = DEFAULT_EDITOR_SETTINGS.autoUpdateJdbc;
  editAutoUpdateMcp.value = DEFAULT_EDITOR_SETTINGS.autoUpdateMcp;
  editAutoUpdatePlugins.value = DEFAULT_EDITOR_SETTINGS.autoUpdatePlugins;
  editSidebarObjectInfoMode.value = DEFAULT_EDITOR_SETTINGS.sidebarObjectInfoMode;
  editSidebarAllowHorizontalScroll.value = DEFAULT_EDITOR_SETTINGS.sidebarAllowHorizontalScroll;
  editSidebarShowConnectionEndpoints.value = DEFAULT_EDITOR_SETTINGS.sidebarShowConnectionEndpoints;
  editSidebarHoverEnabled.value = DEFAULT_EDITOR_SETTINGS.sidebarHoverEnabled;
  editSidebarHoverDelay.value = DEFAULT_EDITOR_SETTINGS.sidebarHoverDelay;
  editSidebarShowTooltips.value = DEFAULT_EDITOR_SETTINGS.sidebarShowTooltips;
  editSidebarIndent.value = DEFAULT_EDITOR_SETTINGS.sidebarIndent;
  editSidebarFontSize.value = DEFAULT_EDITOR_SETTINGS.sidebarFontSize;
  editSidebarDensity.value = DEFAULT_EDITOR_SETTINGS.sidebarDensity;
  editSidebarConnectionIconStyle.value = DEFAULT_EDITOR_SETTINGS.sidebarConnectionIconStyle;
  editSidebarHiddenTablePrefixes.value = DEFAULT_EDITOR_SETTINGS.sidebarHiddenTablePrefixes.join("\n");
  editSidebarCopyTableNameSeparator.value = DEFAULT_EDITOR_SETTINGS.sidebarCopyTableNameSeparator;
  editSidebarCopyTableNameIncludeSchema.value = DEFAULT_EDITOR_SETTINGS.sidebarCopyTableNameIncludeSchema;
  editRedisKeyTemplates.value = normalizeRedisKeyTemplates(DEFAULT_EDITOR_SETTINGS.redisKeyTemplates).join("\n");
  editRedisDatabaseDisplayLimit.value = DEFAULT_EDITOR_SETTINGS.redisDatabaseDisplayLimit;
  editExportBatchSize.value = DEFAULT_EDITOR_SETTINGS.exportBatchSize;
  editPreferredExportPath.value = DEFAULT_EDITOR_SETTINGS.preferredExportPath;
  editDamengClientBinDir.value = DEFAULT_EDITOR_SETTINGS.damengClientBinDir;
  editAutoOpenExportFolder.value = DEFAULT_EDITOR_SETTINGS.autoOpenExportFolder;
  editApplyColumnFormattersOnExport.value = DEFAULT_EDITOR_SETTINGS.applyColumnFormattersOnExport;
  editCsvWithoutBom.value = DEFAULT_EDITOR_SETTINGS.csvWithoutBom;
  editCsvQuoteMode.value = DEFAULT_EDITOR_SETTINGS.csvQuoteMode;
  editCsvNullMode.value = DEFAULT_EDITOR_SETTINGS.csvNullMode;
  editQueryResultExportFileNameSource.value = DEFAULT_EDITOR_SETTINGS.queryResultExportFileNameSource;
  editGlobalNumberGrouping.value = DEFAULT_EDITOR_SETTINGS.globalNumberGrouping;
  editGlobalDateTimeDisplayFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeDisplayFormat;
  editGlobalDateTimeExportFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeExportFormat;
  editGlobalDateTimeImportFormat.value = DEFAULT_EDITOR_SETTINGS.globalDateTimeImportFormat;
  editExportRowLimitEnabled.value = DEFAULT_EDITOR_SETTINGS.exportRowLimitEnabled;
  editExportRowLimit.value = DEFAULT_EDITOR_SETTINGS.exportRowLimit;
  editQueryExportKeysetOptimizationEnabled.value = DEFAULT_EDITOR_SETTINGS.queryExportKeysetOptimizationEnabled;
  editUpdateDownloadSource.value = DEFAULT_EDITOR_SETTINGS.updateDownloadSource;
  editUpdateChannel.value = DEFAULT_EDITOR_SETTINGS.updateChannel;
  editToolbarItems.value = { ...DEFAULT_EDITOR_SETTINGS.toolbarItems };
  editToolbarItemOrder.value = [...DEFAULT_EDITOR_SETTINGS.toolbarItemOrder];
  editSnippets.value = DEFAULT_SQL_SNIPPETS.map((s) => ({ ...s }));
  editSnippetTriggerKey.value = DEFAULT_EDITOR_SETTINGS.snippetTriggerKey;
  editSqlShortcuts.value = DEFAULT_SQL_SHORTCUTS.map(editableSqlShortcut);
}

function addTableColumnTemplateRow() {
  const row = createEmptyTableColumnTemplateRow();
  row.overrides.push({
    id: uuid(),
    databaseType: editTableColumnTemplateDatabaseType.value,
    dataType: "",
  });
  editTableColumnTemplateRows.value.push(row);
}

function removeTableColumnTemplateRow(id: string) {
  const row = editTableColumnTemplateRows.value.find((item) => item.id === id);
  if (!row) return;
  if (row.overrides.some((override) => override.databaseType === editTableColumnTemplateDatabaseType.value)) {
    row.overrides = row.overrides.filter((override) => override.databaseType !== editTableColumnTemplateDatabaseType.value);
    if (row.overrides.length > 0) return;
  }
  editTableColumnTemplateRows.value = editTableColumnTemplateRows.value.filter((item) => item.id !== id);
}

function moveTableColumnTemplateRow(sourceId: string, targetId: string, placement: "before" | "after") {
  if (!sourceId || sourceId === targetId) return;
  const rows = [...editTableColumnTemplateRows.value];
  const sourceIndex = rows.findIndex((row) => row.id === sourceId);
  const targetIndex = rows.findIndex((row) => row.id === targetId);
  if (sourceIndex === -1 || targetIndex === -1) return;
  const [source] = rows.splice(sourceIndex, 1);
  if (!source) return;
  const nextTargetIndex = rows.findIndex((row) => row.id === targetId);
  const insertIndex = placement === "after" ? nextTargetIndex + 1 : nextTargetIndex;
  rows.splice(nextTargetIndex === -1 ? rows.length : insertIndex, 0, source);
  editTableColumnTemplateRows.value = rows;
}

function cleanupTableColumnTemplatePointerDrag() {
  tableColumnTemplatePointerDragCleanup?.();
  tableColumnTemplatePointerDragCleanup = null;
  draggedTableColumnTemplateRowId.value = null;
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
}

function startTableColumnTemplateRowDrag(id: string, event: PointerEvent) {
  if (event.button !== 0) return;
  event.preventDefault();
  cleanupTableColumnTemplatePointerDrag();
  draggedTableColumnTemplateRowId.value = id;
  document.body.style.cursor = "grabbing";
  document.body.style.userSelect = "none";

  const onPointerMove = (moveEvent: PointerEvent) => {
    const sourceId = draggedTableColumnTemplateRowId.value;
    if (!sourceId) return;
    const targetRow = document.elementFromPoint(moveEvent.clientX, moveEvent.clientY)?.closest<HTMLElement>("[data-table-column-template-row-id]");
    const targetId = targetRow?.dataset.tableColumnTemplateRowId;
    if (!targetRow || !targetId || targetId === sourceId) return;
    const rect = targetRow.getBoundingClientRect();
    moveTableColumnTemplateRow(sourceId, targetId, moveEvent.clientY > rect.top + rect.height / 2 ? "after" : "before");
  };
  const onPointerUp = () => cleanupTableColumnTemplatePointerDrag();

  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", onPointerUp, { once: true });
  window.addEventListener("pointercancel", onPointerUp, { once: true });
  tableColumnTemplatePointerDragCleanup = () => {
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerUp);
  };
}

function tableColumnTemplateTypeOptions(databaseType: DatabaseType): string[] {
  return getDataTypeOptions(databaseType);
}

function tableColumnTemplateDataTypeForSelectedDatabase(row: TableColumnTemplateGridRow): string {
  return row.overrides.find((override) => override.databaseType === editTableColumnTemplateDatabaseType.value)?.dataType ?? "";
}

function tableColumnTemplateBaseTypeForSelectedDatabase(row: TableColumnTemplateGridRow): string {
  return splitDataType(tableColumnTemplateDataTypeForSelectedDatabase(row)).baseType;
}

function tableColumnTemplateLengthForSelectedDatabase(row: TableColumnTemplateGridRow): string {
  return dataTypeLengthInputValue(editTableColumnTemplateDatabaseType.value, tableColumnTemplateDataTypeForSelectedDatabase(row));
}

function setTableColumnTemplateDataTypeForSelectedDatabase(row: TableColumnTemplateGridRow, value: string) {
  const dataType = value.trim();
  const databaseType = editTableColumnTemplateDatabaseType.value;
  const existing = row.overrides.find((override) => override.databaseType === databaseType);
  if (!dataType) {
    row.overrides = row.overrides.filter((override) => override.databaseType !== databaseType);
    return;
  }
  if (existing) {
    existing.dataType = dataType;
  } else {
    row.overrides.push({ id: uuid(), databaseType, dataType });
  }
}

function setTableColumnTemplateBaseTypeForSelectedDatabase(row: TableColumnTemplateGridRow, value: string) {
  const baseType = value.trim();
  if (!baseType) {
    setTableColumnTemplateDataTypeForSelectedDatabase(row, "");
    return;
  }
  const databaseType = editTableColumnTemplateDatabaseType.value;
  setTableColumnTemplateDataTypeForSelectedDatabase(row, combineDataTypeForDatabase(databaseType, baseType, getDefaultLengthForType(databaseType, baseType)));
}

function setTableColumnTemplateLengthForSelectedDatabase(row: TableColumnTemplateGridRow, value: string) {
  const databaseType = editTableColumnTemplateDatabaseType.value;
  const baseType = tableColumnTemplateBaseTypeForSelectedDatabase(row);
  if (!baseType || isDataTypeLengthDisabled(databaseType, baseType)) return;
  setTableColumnTemplateDataTypeForSelectedDatabase(row, combineDataTypeForDatabase(databaseType, baseType, value));
}

function isTableColumnTemplateLengthDisabled(row: TableColumnTemplateGridRow): boolean {
  const baseType = tableColumnTemplateBaseTypeForSelectedDatabase(row);
  return !baseType || isDataTypeLengthDisabled(editTableColumnTemplateDatabaseType.value, baseType);
}

function onExecuteModeChange(v: any) {
  if (v === "all" || v === "current") editExecuteMode.value = v;
}

function onDefaultTransactionModeChange(v: any) {
  if (v === "auto" || v === "manual") editDefaultTransactionMode.value = v;
}

function onCompletionTriggerModeChange(v: any) {
  if (v === "manual" || v === "require-prefix" || v === "positional") {
    editCompletionTriggerMode.value = v;
  }
}

function onCompletionMatchModeChange(v: any) {
  if (v === "contains" || v === "fuzzy") {
    editCompletionMatchMode.value = v;
  }
}

function onSnippetTriggerKeyChange(v: any) {
  if (v === "tab" || v === "space" || v === "both") {
    editSnippetTriggerKey.value = v;
  }
}

function onTableCompletionSchemaQualificationChange(v: any) {
  if (v === "never" || v === "collision" || v === "always") {
    editTableCompletionSchemaQualification.value = v;
  }
}

function onTableHoverLookupModeChange(v: any) {
  if (v === "current" || v === "fallback" || v === "always") {
    editTableHoverLookupMode.value = v;
  }
}

function onSqlSemanticDiagnosticsEnabledChange(value: boolean) {
  editSqlSemanticDiagnosticsEnabled.value = value;
  editSqlSemanticDiagnosticsMode.value = value ? "enabled" : "disabled";
}

function onFontFamilyChange(v: any) {
  if (typeof v === "string") editFontFamily.value = v;
}

function onTableFontFamilyChange(v: any) {
  if (typeof v === "string") editTableFontFamily.value = v;
}

function onUiFontFamilyChange(v: any) {
  if (typeof v === "string") {
    editUiFontFamily.value = v;
    uiFontOptionPreview.runNow(v);
  }
}

const themeSelectValue = computed(() => {
  if (editTheme.value === "custom") {
    if (editCustomThemes.value.length > 0) {
      const activeMatch = editCustomThemes.value.find((t) => t.id === editActiveCustomThemeId.value);
      return activeMatch ? `custom:${activeMatch.id}` : `custom:${editCustomThemes.value[0].id}`;
    }
    return "custom";
  }
  return editTheme.value;
});

const themeSelectOptions = computed(() => [
  ...EDITOR_THEMES.filter((theme) => theme.value !== "custom").map((theme) => ({
    value: theme.value,
    label: theme.value === "app" ? t("settings.followAppTheme") : theme.label,
    dark: theme.dark,
    isCustom: false,
  })),
  ...(editCustomThemes.value.length === 0
    ? [
        {
          value: "custom",
          label: t("settings.customTheme") || "Custom Theme",
          dark: true,
          isCustom: true,
        },
      ]
    : editCustomThemes.value.map((theme) => ({
        value: `custom:${theme.id}`,
        label: theme.name,
        dark: true,
        isCustom: true,
      }))),
]);

function onThemeChange(v: any) {
  if (typeof v !== "string") return;
  if (v.startsWith("custom:")) {
    editTheme.value = "custom";
    editActiveCustomThemeId.value = v.slice(7);
  } else if (v === "custom") {
    editTheme.value = "custom";
    if (editCustomThemes.value.length === 0) {
      editCustomThemes.value = JSON.parse(JSON.stringify(DEFAULT_CUSTOM_THEMES));
    }
    editActiveCustomThemeId.value = editCustomThemes.value[0]?.id ?? "default";
  } else {
    editTheme.value = v as typeof DEFAULT_EDITOR_SETTINGS.theme;
  }
}

function handleThemeSave(updatedThemes: CustomTheme[], activeId: string) {
  editCustomThemes.value = updatedThemes.length > 0 ? updatedThemes : JSON.parse(JSON.stringify(DEFAULT_CUSTOM_THEMES));
  editActiveCustomThemeId.value = activeId || editCustomThemes.value[0]?.id || "default";
  editTheme.value = "custom";
  showThemeCustomizer.value = false;
}

function handleDataGridTypeColorSchemeChange(schemes: DataGridTypeColorScheme[], activeId: string) {
  editDataGridTypeColorSchemes.value = cloneDataGridTypeColorSchemes(schemes);
  editActiveDataGridTypeColorSchemeId.value = activeId;
}

const activeDataGridTypeColorSchemeName = computed(() => {
  if (editActiveDataGridTypeColorSchemeId.value === DATA_GRID_TYPE_COLOR_SCHEME_AUTO_ID) return t("settings.dataGridTypeColorSchemeAuto");
  return editDataGridTypeColorSchemes.value.find((scheme) => scheme.id === editActiveDataGridTypeColorSchemeId.value)?.name ?? t("settings.dataGridTypeColorSchemeAuto");
});

function onDisconnectTabHandlingModeChange(v: any) {
  if (v === "close-tabs" || v === "keep-tabs-clear-results" || v === "keep-tabs-keep-results") {
    editDisconnectTabHandlingMode.value = v;
  }
}

function onDeleteConnectionTabHandlingModeChange(v: any) {
  if (v === "close-tabs" || v === "keep-sql-tabs" || v === "keep-pinned-sql-tabs" || v === "keep-all-tabs") {
    editDeleteConnectionTabHandlingMode.value = v;
  }
}

function onLocaleChange(v: any) {
  if (typeof v !== "string") return;
  localeOptionPreview.cancel();
  void setLocale(v as Locale);
}

function onUiScaleChange(value: unknown) {
  const next = Number(value);
  if (!Number.isFinite(next)) return;
  editUiScale.value = next;
}

function onUpdateDownloadSourceChange(v: any) {
  if (v === "official" || v === "cnb") editUpdateDownloadSource.value = v;
}

function onUpdateChannelChange(v: any) {
  if (v === "stable" || v === "beta") editUpdateChannel.value = v;
}

function setSidebarObjectDisplay(value: "grouped" | "simple") {
  editSidebarObjectDisplay.value = value;
}

function setRoutineSourceOpenMode(value: "query-tab" | "dialog") {
  editRoutineSourceOpenMode.value = value;
}

function setDdlOpenMode(value: unknown) {
  if (value === "dialog" || value === "tab") editDdlOpenMode.value = value;
}

function setDoubleClickStringSelectionMode(value: unknown) {
  if (value === "content" || value === "word") editDoubleClickStringSelectionMode.value = value;
}

function setIconTheme(value: DesktopIconTheme) {
  editIconTheme.value = value;
}

function onShortcutChange(actionId: ShortcutActionId, value: any) {
  if (typeof value !== "string") return;
  const definition = SHORTCUT_DEFINITIONS.find((item) => item.id === actionId);
  if (!definition) return;
  editShortcuts.value = { ...editShortcuts.value, [actionId]: value };
}

function onShortcutKeydown(actionId: ShortcutActionId, event: KeyboardEvent) {
  event.preventDefault();
  event.stopPropagation();
  if (editingShortcutId.value !== actionId) return;
  if (event.key === "Escape") {
    editingShortcutId.value = null;
    return;
  }
  const definition = SHORTCUT_DEFINITIONS.find((item) => item.id === actionId);
  if (definition?.supportsModifierDoubleTap) modifierDoubleTapRecorder.handleKeydown(event);
  const shortcut = definition?.inputKind === "modifier-only" ? eventToModifierOnlyShortcut(event) : eventToShortcut(event);
  if (!shortcut) return;
  commitCapturedShortcut(actionId, shortcut);
}

function onShortcutKeyup(actionId: ShortcutActionId, event: KeyboardEvent) {
  if (editingShortcutId.value !== actionId || !shortcutDefinitionById(actionId)?.supportsModifierDoubleTap) return;
  event.stopPropagation();
  const shortcut = modifierDoubleTapRecorder.handleKeyup(event);
  if (shortcut) commitCapturedShortcut(actionId, shortcut);
}

function commitCapturedShortcut(actionId: ShortcutActionId, shortcut: string) {
  modifierDoubleTapRecorder.reset();
  // macOS 上 ⌘H/⌥⌘H 由系统保留（Hide / Hide Others），配置层一旦绑定并在
  // CodeMirror 中 preventDefault，AppKit 菜单的 key equivalent 就无法触发
  // （#9068 的配置层复现），故此处输入时直接拒绝。
  if (isReservedShortcut(shortcut)) {
    toast(t("settings.shortcutReserved"), 3000);
    editingShortcutId.value = null;
    return;
  }
  // 草稿必须正好等于落盘值：否则“未保存”状态永远消不掉，#9881 里
  // 「应用」点了没反应、「应用并关闭」每次都弹未保存确认。
  const captured = resolveCapturedShortcutEdit(actionId, shortcut, editShortcuts.value);
  if (captured.rejectedByPlatformDefault) {
    toast(t("settings.shortcutPlatformDefault"), 3000);
    editingShortcutId.value = null;
    return;
  }
  if (captured.changed) {
    editShortcuts.value = captured.shortcuts;
  } else {
    onShortcutChange(actionId, shortcut);
  }
  editingShortcutId.value = null;
}

function formatShortcutPill(shortcut: string): string {
  return formatShortcutDisplay(shortcut);
}

const shortcutPressShortcutLabel = computed(() => t("settings.shortcutPressShortcut"));
// #9144: `label.length + 2em` under-sizes CJK placeholders wherever the
// environment's fallback font advances wider than 1em (user report: 15px/char
// at a 13px font → the last glyph clipped mid-stroke). Measure a hidden mirror
// span carrying the same box + typography classes as the capture inputs
// instead; the char-count formula only survives as the pre-measurement
// fallback. The +2px cushion absorbs sub-pixel rounding differences between
// the mirror span and the real input.
const shortcutPressShortcutInputWidth = ref(`${shortcutPressShortcutLabel.value.length + 2}em`);
const shortcutPlaceholderMirrorRef = ref<HTMLElement | null>(null);
const shortcutPlaceholderMirrorWidth = useMeasuredWidth(shortcutPlaceholderMirrorRef, 0, [shortcutPressShortcutLabel]);
watch(shortcutPlaceholderMirrorWidth, (width) => {
  if (width > 0) {
    shortcutPressShortcutInputWidth.value = `${Math.ceil(width) + 2}px`;
  }
});

function focusShortcutInput(actionId: ShortcutActionId) {
  editingShortcutId.value = actionId;
  const input = document.querySelector<HTMLInputElement>(`[data-shortcut-input="${actionId}"]`);
  requestAnimationFrame(() => {
    input?.focus();
    input?.select();
  });
}

function cancelShortcutEdit() {
  editingShortcutId.value = null;
}

function resetShortcut(actionId: ShortcutActionId) {
  modifierDoubleTapRecorder.reset();
  const definition = SHORTCUT_DEFINITIONS.find((item) => item.id === actionId);
  if (!definition) return;
  // The static definition default is the macOS literal for a few actions
  // (selection-occurrence), so the reset must go through the same persisted
  // normalization as capture — otherwise Windows drafts a key that can never
  // save and silently flips to the platform default on apply.
  editShortcuts.value = normalizeShortcutSettings({
    ...editShortcuts.value,
    [actionId]: definition.defaultShortcut,
  });
}

function clearShortcut(actionId: ShortcutActionId) {
  modifierDoubleTapRecorder.reset();
  editShortcuts.value = { ...editShortcuts.value, [actionId]: "" };
}

/**
 * #11787：把焦点交给录入按钮并返回是否成功。录入期间 App.vue 的三条 capture 阶段
 * 分支只看**焦点元素**是否带 `data-shortcut-recorder` 才让路，而 macOS 的 WKWebView
 * （沿用 Safari 规则）点击按钮不会给按钮焦点，所以进入录入态必须显式 focus，不能只
 * 靠点击。
 */
async function focusShortcutRecorderButton(): Promise<boolean> {
  await nextTick();
  const button = document.querySelector<HTMLElement>(SHORTCUT_RECORDER_SELECTOR);
  if (!button) return false;
  button.focus();
  return true;
}

/**
 * 录入态的唯一写入口：本地状态与宿主侧开关一起变。桌面端要让宿主在录入期间放下 WebView2
 * 的浏览器加速键（`F5`/`Ctrl+R`、`Ctrl+F`、`Ctrl+P`、`F12`……），否则那批键在页面之前就被
 * 消费掉——既录不进搜索框，按下 `F5` 还会重载整个 webview 丢掉录入现场。幂等过滤避免重复 IPC。
 */
function applyShortcutRecording(recording: boolean) {
  if (shortcutRecording.value === recording) return;
  shortcutRecording.value = recording;
  // 宿主侧是尽力而为的增强：失败只降级成「那批浏览器加速键仍录不进来」，错误由 api 层记录，
  // 不再额外打扰用户。
  void setShortcutRecording(recording).catch(() => undefined);
}

async function toggleShortcutRecording() {
  if (shortcutRecording.value) {
    applyShortcutRecording(false);
    return;
  }
  applyShortcutRecording(true);
  // 没有焦点就没有让路依据：宁可退回未录入态，也不要留下一个「显示正在录入、实际
  // 吞不掉任何按键」的空转状态。
  if (!(await focusShortcutRecorderButton())) applyShortcutRecording(false);
}

function stopShortcutRecording() {
  applyShortcutRecording(false);
}

function onShortcutRecorderBlur() {
  // 窗口失焦不算放弃录入：被系统抢占的组合（Win+*、Alt+Tab、系统保留热键）本来就
  // 到不了页面，但按下它们会把焦点带走（#11787 的实测反馈），此时把录入态一起丢掉，
  // 用户回到 DBX 后按的键就会被当普通快捷键执行。窗口重新获得焦点时再把焦点还给
  // 录入按钮（见 onShortcutRecordingWindowFocus）。
  if (!document.hasFocus()) return;
  // 焦点转移到应用内的其它元素（点了搜索框、某一行……）才是真的放弃录入。
  stopShortcutRecording();
}

function onShortcutRecordingWindowBlur() {
  shortcutRecordingWindowActive.value = false;
}

function onShortcutRecordingWindowFocus() {
  shortcutRecordingWindowActive.value = true;
  if (!shortcutRecording.value) return;
  void nextTick().then(() => {
    if (!shortcutRecording.value) return;
    // 别抢用户“一回来就点”的那个控件：窗口激活后焦点可能已经落到搜索框/某一行上，
    // 此时把焦点抢回录入按钮会让这次点击白点一下（那种情况 blur 已经按应用内规则
    // 结束录入）。只有焦点没有归属（body）或本来就还在录入按钮上时才恢复。
    const active = document.activeElement;
    const activeIsControl = active instanceof HTMLElement && active !== document.body && active !== document.documentElement && !active.closest(SHORTCUT_RECORDER_SELECTOR);
    if (activeIsControl) return;
    void focusShortcutRecorderButton().then((focused) => {
      // 录入表面已不存在（换了页签、设置被关掉）时不保留空转的录入态。
      if (!focused) applyShortcutRecording(false);
    });
  });
}

function onShortcutRecorderKeydown(event: KeyboardEvent) {
  if (!shortcutRecording.value) return;
  // 录入态必须吞掉这次按键：既不执行真实快捷键命令（App.vue 的 window keydown
  // 以 defaultPrevented 让路），也不让 Space/Enter 再去触发按钮自身的 click
  // 把录入态点掉。
  event.preventDefault();
  event.stopPropagation();
  const action = shortcutRecorderAction(event);
  if (!action) return;
  if (action.type === "exit") {
    stopShortcutRecording();
    return;
  }
  if (action.type === "clear") {
    shortcutSearchQuery.value = "";
    return;
  }
  shortcutSearchQuery.value = action.query;
}

function setAppLayout(value: InterfaceLayout) {
  editAppLayout.value = value;
}

function setTabLayout(value: "scroll" | "wrap") {
  editTabLayout.value = value;
}

function setTabPlacement(value: TabPlacement) {
  editTabPlacement.value = value;
}

function setTabGroupMode(value: TabGroupMode) {
  editTabGroupMode.value = value;
}

function setTabSortMode(value: TabSortMode) {
  editTabSortMode.value = value;
}

function setTabMaxWidth(value: number) {
  editTabMaxWidth.value = normalizeTabMaxWidth(value);
}

function setTabGroupRows(value: TabGroupRowMode) {
  editTabGroupRows.value = value;
}

function setSidebarActivation(value: "single" | "double") {
  editSidebarActivation.value = value;
}

function setSidebarColumnDoubleClickAction(value: "structure" | "query") {
  editSidebarColumnDoubleClickAction.value = value;
}

// Custom AI skill root (read-only SKILL.md discovery; desktop-only, prd 09-21-public-skill-loader).
const customSkillRootDraft = ref("");
watch(
  () => settingsStore.desktopSettings.custom_ai_skill_root,
  (value) => {
    customSkillRootDraft.value = value ?? "";
  },
  { immediate: true },
);
async function commitCustomSkillRoot() {
  const trimmed = customSkillRootDraft.value.trim();
  if ((settingsStore.desktopSettings.custom_ai_skill_root ?? "") === trimmed) return;
  await settingsStore.updateDesktopSettings({ custom_ai_skill_root: trimmed || null });
}
async function pickPreferredExportPath() {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    directory: true,
    multiple: false,
    title: t("settings.preferredExportPathChoose"),
    defaultPath: editPreferredExportPath.value.trim() || undefined,
  });
  if (typeof selected !== "string" || !selected.trim()) return;
  editPreferredExportPath.value = selected.trim();
}
async function pickDamengClientBinDir() {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    directory: true,
    multiple: false,
    title: t("settings.damengClientBinDirChoose"),
    defaultPath: editDamengClientBinDir.value.trim() || undefined,
  });
  if (typeof selected !== "string" || !selected.trim()) return;
  editDamengClientBinDir.value = selected.trim();
}

async function pickCustomSkillRoot() {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({ directory: true, multiple: false, title: t("settings.aiSkillRoot") });
  if (typeof selected !== "string" || !selected) return;
  customSkillRootDraft.value = selected;
  await settingsStore.updateDesktopSettings({ custom_ai_skill_root: selected });
}

const activeSettingsTab = ref("appearance");
const formatterMode = ref<"form" | "json">("form");
const dbTypeOptions: DatabaseType[] = ["postgres", "mysql", "sqlite", "sqlserver", "mongodb", "redis", "elasticsearch", "clickhouse"];
function dbTypeLabel(dbType: DatabaseType): string {
  return databaseManifestEntry(dbType)?.label ?? dbType;
}
watch(
  () => [settingsVisible.value, props.initialTab, props.navigationRequestId] as const,
  ([visible, initialTab]) => {
    if (!visible) return;
    if (initialTab) {
      activeSettingsTab.value = resolveSettingsCategory(initialTab);
    }
    if (activeSettingsTab.value === "about" && !appSupportInfo.value) {
      void refreshAppSupportInfo();
    }
  },
  { immediate: true },
);
watch(activeSettingsTab, (tab) => {
  if (tab === "about" && !appSupportInfo.value) {
    void refreshAppSupportInfo();
  }
});
const settingsContentScrollRef = ref<HTMLElement | null>(null);
const isWeb = !isTauriRuntime();
const appSupportInfo = ref<AppSupportInfo | null>(null);
const appSupportInfoLoading = ref(false);
const appSupportInfoError = ref("");
const appSupportInfoCopied = ref(false);
const appSupportInfoLabels = computed<AppSupportInfoLabels>(() => ({
  appVersion: t("settings.supportInfoAppVersion"),
  runtime: t("settings.supportInfoRuntime"),
  runtimeDesktop: t("settings.supportInfoRuntimeDesktop"),
  runtimeWeb: t("settings.supportInfoRuntimeWeb"),
  operatingSystem: t("settings.supportInfoOperatingSystem"),
  architecture: t("settings.supportInfoArchitecture"),
  userAgent: t("settings.supportInfoUserAgent"),
  databaseTypes: t("settings.supportInfoDatabaseTypes"),
  localDriverVersions: t("settings.supportInfoLocalDriverVersions"),
  aiProviders: t("settings.supportInfoAiProviders"),
  unknown: t("settings.supportInfoUnknown"),
}));
const appSupportInfoRows = computed(() => {
  if (!appSupportInfo.value) return [];
  const info = appSupportInfo.value;
  return buildAppSupportInfoRows(info, appSupportInfoLabels.value).map((row) => {
    const details: string[] = [];
    if (row.key === "appVersion") {
      if (info.databaseTypes?.length) details.push(`${appSupportInfoLabels.value.databaseTypes}: ${info.databaseTypes.join(", ")}`);
      if (info.localDriverVersions?.length) {
        details.push(`${appSupportInfoLabels.value.localDriverVersions}: ${info.localDriverVersions.map((driver) => `${driver.dbType} ${driver.version}`).join(", ")}`);
      }
    }
    if (row.key === "operatingSystem") {
      if (info.userAgent?.trim()) details.push(`${appSupportInfoLabels.value.userAgent}: ${info.userAgent.trim()}`);
      if (info.aiProviders?.length) details.push(`${appSupportInfoLabels.value.aiProviders}: ${info.aiProviders.join(", ")}`);
    }
    return { ...row, tooltip: details.join("\n") };
  });
});
const settingsCategoryNav = computed<{ value: SettingsCategory; label: string }[]>(() => [
  { value: "appearance", label: t("settings.appearanceTab") },
  { value: "editor", label: t("settings.editorTab") },
  { value: "formatter", label: t("settings.sqlFormatterTab") },
  { value: "navigation", label: t("settings.navigationTab") },
  { value: "data", label: t("settings.dataTab") },
  { value: "backups" as const, label: t("databaseBackup.title") },
  { value: "tunnels", label: t("settings.tunnelsTab") },
  { value: "shortcuts", label: t("settings.shortcutsTab") },
  { value: "snippets", label: t("settings.snippetsTab") },
  ...(isWeb ? [{ value: "security" as const, label: t("settings.securityTab") }] : []),
  { value: "about", label: t("settings.aboutTab") },
]);
const settingsTabsWithApplyFooter = new Set<SettingsCategory>(["editor", "formatter", "appearance", "navigation", "data", "shortcuts", "snippets"]);

function hasSettingsApplyFooter(value: SettingsCategory): boolean {
  return settingsTabsWithApplyFooter.has(value);
}

function settingsCategoryButton(value: SettingsCategory): string {
  return [
    "settings-category-button w-auto shrink-0 whitespace-nowrap rounded-md px-3 py-2 text-left text-sm transition-colors lg:w-full",
    value === activeSettingsTab.value ? "settings-category-button--active bg-primary text-primary-foreground shadow-sm" : "text-muted-foreground hover:bg-muted hover:text-foreground",
  ].join(" ");
}

const settingsSearchQuery = ref("");
const settingsSearchOpen = ref(false);
const settingsSearchActiveIndex = ref(0);
const settingsSearchInputContainerRef = ref<HTMLElement | null>(null);
const highlightedSettingsSearchTargetId = ref("");
let highlightedSettingsSearchElement: HTMLElement | null = null;
let highlightedSettingsSearchOriginalClasses: ReadonlySet<string> | null = null;
let pendingSettingsSearchResult: SettingsSearchEntry | null = null;
const pendingSettingsSearchNavigation = shallowRef<{ result: SettingsSearchEntry; delivered: boolean } | null>(null);
let settingsSearchHighlightTimer: ReturnType<typeof window.setTimeout> | null = null;
let settingsSearchHighlightAnimationHandler: ((event: AnimationEvent) => void) | null = null;
const settingsSearchHighlightClasses = ["rounded-md", "bg-primary/5", "transition-[box-shadow,background-color]", "duration-200", "settings-search-highlight-breathe"];

const settingsSearchCategoryLabels = computed(() => Object.fromEntries(settingsCategoryNav.value.map((category) => [category.value, category.label])) as Record<SettingsCategory, string>);
const settingsSearchEntries = computed(() =>
  resolveSettingsSearchEntries(
    [...SETTINGS_SEARCH_DEFINITIONS, ...createShortcutSettingsSearchDefinitions(SHORTCUT_DEFINITIONS)],
    {
      isWeb,
      hasSqlServerConnection: hasSqlServerConnection.value,
      sqlServerSpaceConfirmsCompletionEnabled: settingsStore.editorSettings.sqlServerSpaceConfirmsCompletion || editSqlServerSpaceConfirmsCompletion.value,
      visibleCategories: new Set(settingsCategoryNav.value.map((category) => category.value)),
    },
    translateWithExecuteShortcut,
    settingsSearchCategoryLabels.value,
  ),
);
const settingsSearchActive = computed(() => Boolean(settingsSearchQuery.value.trim()));
const settingsSearchResults = computed(() => (settingsSearchActive.value ? searchSettings(settingsSearchEntries.value, settingsSearchQuery.value, currentLocale(), Infinity) : []));
const settingsSearchVisible = computed(() => settingsSearchOpen.value && settingsSearchActive.value);
const settingsSearchResultGroups = computed(() => {
  const groups = new Map<SettingsCategory, { categoryLabel: string; results: (typeof settingsSearchResults.value)[number][] }>();
  for (const result of settingsSearchResults.value) {
    const group = groups.get(result.category) ?? { categoryLabel: result.categoryLabel, results: [] };
    group.results.push(result);
    groups.set(result.category, group);
  }
  return Array.from(groups, ([category, group]) => ({ category, ...group }));
});

function clearSettingsSearchHighlight() {
  if (settingsSearchHighlightTimer) {
    window.clearTimeout(settingsSearchHighlightTimer);
    settingsSearchHighlightTimer = null;
  }
  if (highlightedSettingsSearchElement && settingsSearchHighlightAnimationHandler) {
    highlightedSettingsSearchElement.removeEventListener("animationend", settingsSearchHighlightAnimationHandler);
  }
  settingsSearchHighlightAnimationHandler = null;
  // Only strip classes the highlight itself introduced. Highlight targets are
  // picked (see findSettingsSearchHighlightTarget) partly because they already
  // carry classes from this list such as rounded-md; removing them blindly
  // would delete the element's own styling and leave a square-cornered border
  // behind after the highlight is gone.
  for (const highlightClass of settingsSearchHighlightClasses) {
    if (!highlightedSettingsSearchOriginalClasses?.has(highlightClass)) highlightedSettingsSearchElement?.classList.remove(highlightClass);
  }
  highlightedSettingsSearchOriginalClasses = null;
  highlightedSettingsSearchElement = null;
  highlightedSettingsSearchTargetId.value = "";
}

function resetSettingsSearchState() {
  settingsSearchQuery.value = "";
  settingsSearchOpen.value = false;
  settingsSearchActiveIndex.value = 0;
  pendingSettingsSearchResult = null;
  pendingSettingsSearchNavigation.value = null;
  shortcutSearchQuery.value = "";
  applyShortcutRecording(false);
  clearSettingsSearchHighlight();
}

function exitSettingsSearch() {
  settingsSearchQuery.value = "";
  settingsSearchOpen.value = false;
}

async function focusSettingsSearchInput() {
  await nextTick();
  settingsSearchInputContainerRef.value?.querySelector<HTMLInputElement>("input")?.focus();
}

function settingsSearchTargetClass(targetId: string): string {
  return highlightedSettingsSearchTargetId.value === targetId ? "ring-2 ring-primary ring-offset-2 ring-offset-background transition-shadow" : "";
}

function onSettingsCategoryClick(category: SettingsCategory) {
  settingsSearchOpen.value = false;
  activeSettingsTab.value = category;
}

function applySettingsSearchRoute(result: SettingsSearchEntry) {
  if (result.route?.formatterMode) formatterMode.value = result.route.formatterMode;
}

function revealSettingsSearchTarget(result: SettingsSearchEntry) {
  pendingSettingsSearchNavigation.value = { result, delivered: false };
}

function settingsSearchRouteIsActive(result: SettingsSearchEntry): boolean {
  return settingsVisible.value && activeSettingsTab.value === result.category && (!result.route?.formatterMode || formatterMode.value === result.route.formatterMode);
}

function watchSettingsSearchNavigation() {
  // Cancel synchronously, including a leave-and-return within one render cycle.
  watch(
    [settingsVisible, activeSettingsTab, formatterMode],
    () => {
      const request = pendingSettingsSearchNavigation.value;
      if (request && !settingsSearchRouteIsActive(request.result)) pendingSettingsSearchNavigation.value = null;
      if (pendingSettingsSearchResult && !settingsSearchRouteIsActive(pendingSettingsSearchResult)) pendingSettingsSearchResult = null;
    },
    { flush: "sync" },
  );
  watch(
    [pendingSettingsSearchNavigation, settingsContentScrollRef],
    ([request, root], _previous, onCleanup) => {
      if (!request || request.delivered || !root || !settingsSearchRouteIsActive(request.result)) return;
      const navigation = request;
      const container = root;
      let cancelled = false;
      const observer = new MutationObserver(() => void revealMountedTarget());
      onCleanup(() => {
        cancelled = true;
        observer.disconnect();
      });
      async function revealMountedTarget() {
        if (cancelled || navigation.delivered || pendingSettingsSearchNavigation.value !== navigation || !settingsSearchRouteIsActive(navigation.result)) return;
        const result = navigation.result;
        const searchRoot = container.querySelector<HTMLElement>(`[data-settings-search-id="${result.targetId}"]`);
        // Reka Presence mounts tab children after an additional render. Wait for
        // the real DOM and component ref rather than guessing a number of ticks.
        if (!searchRoot || searchRoot.closest("[hidden]")) return;
        navigation.delivered = true;
        observer.disconnect();
        if (cancelled || pendingSettingsSearchNavigation.value !== request || !settingsSearchRouteIsActive(result) || !container.contains(searchRoot)) return;
        highlightSettingsSearchTarget(result, searchRoot);
      }
      observer.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden"] });
      void revealMountedTarget();
    },
    { flush: "post" },
  );
}

function highlightSettingsSearchTarget(result: SettingsSearchEntry, searchRoot: HTMLElement) {
  const target = findSettingsSearchHighlightTarget(searchRoot, result.title);
  target.scrollIntoView({ block: "center", behavior: "smooth" });
  clearSettingsSearchHighlight();
  if (target === searchRoot) {
    highlightedSettingsSearchTargetId.value = result.targetId;
  }
  // Remember the classes the target already owned so cleanup can remove only
  // what the highlight added, never the element's original styling.
  highlightedSettingsSearchOriginalClasses = new Set(target.classList);
  target.classList.add(...settingsSearchHighlightClasses);
  highlightedSettingsSearchElement = target;

  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) {
    settingsSearchHighlightTimer = window.setTimeout(clearSettingsSearchHighlight, 1500);
    return;
  }
  settingsSearchHighlightAnimationHandler = (event) => {
    if (event.animationName === "settings-search-highlight-breathe") clearSettingsSearchHighlight();
  };
  target.addEventListener("animationend", settingsSearchHighlightAnimationHandler);
}

async function selectSettingsSearchResult(result: SettingsSearchEntry) {
  pendingSettingsSearchNavigation.value = null;
  pendingSettingsSearchResult = null;
  if (result.shortcutId) shortcutSearchQuery.value = result.title;
  applySettingsSearchRoute(result);
  settingsSearchQuery.value = "";
  settingsSearchOpen.value = false;
  settingsSearchActiveIndex.value = 0;
  if (activeSettingsTab.value === result.category) {
    await revealSettingsSearchTarget(result);
    return;
  }
  activeSettingsTab.value = result.category;
  pendingSettingsSearchResult = result;
}

function onSettingsSearchKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    exitSettingsSearch();
    return;
  }
  if (!settingsSearchActive.value || !["ArrowDown", "ArrowUp", "Enter"].includes(event.key)) return;
  const results = settingsSearchResults.value;
  if (!results.length) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    settingsSearchOpen.value = true;
    const direction = event.key === "ArrowDown" ? 1 : -1;
    settingsSearchActiveIndex.value = (settingsSearchActiveIndex.value + direction + results.length) % results.length;
    void nextTick(() => {
      const activeResult = settingsSearchResults.value[settingsSearchActiveIndex.value];
      if (activeResult) document.getElementById(`settings-search-result-${activeResult.id}`)?.scrollIntoView({ block: "nearest" });
    });
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    void selectSettingsSearchResult(results[settingsSearchActiveIndex.value] ?? results[0]);
  }
}

async function resetSettingsContentScroll() {
  await nextTick();
  const scroller = settingsContentScrollRef.value;
  if (scroller) scroller.scrollTop = 0;
}

function openExternalUrl(_url: string) {}

async function copyDebugLogs() {
  await copyToClipboard(await getDebugLogBundleText());
  debugLogCopied.value = true;
  window.setTimeout(() => {
    debugLogCopied.value = false;
  }, 1500);
}

function fallbackAppSupportInfo(): AppSupportInfo {
  return {
    appVersion: props.appVersion || "",
    runtime: isWeb ? "web" : "desktop",
    osName: "",
    osVersion: null,
    arch: "",
  };
}

async function refreshAppSupportInfo() {
  if (appSupportInfoLoading.value) return;
  appSupportInfoLoading.value = true;
  appSupportInfoError.value = "";
  try {
    const [info, localDrivers] = await Promise.all([getAppSupportInfo(), listInstalledAgentsLocal().catch(() => [])]);
    const databaseTypes = [
      ...new Set(
        connectionStore.connections
          .map((connection) => {
            const dbType = connection.db_type.trim();
            const profile = connection.driver_profile?.trim();
            return profile && profile !== dbType ? `${dbType}/${profile}` : dbType;
          })
          .filter(Boolean),
      ),
    ].sort();
    const localDriverVersions = localDrivers
      .filter((driver) => driver.installed && driver.installed_version?.trim())
      .map((driver) => ({ dbType: driver.db_type, version: driver.installed_version!.trim() }))
      .sort((a, b) => a.dbType.localeCompare(b.dbType));
    const aiProviders = [
      ...new Set(
        settingsStore.aiConfigs
          .filter((config) => {
            const preset = getAiProviderPreset(config.provider, config.endpoint);
            return config.endpoint.trim() && config.model.trim() && (!preset.requiresApiKey || config.apiKey.trim());
          })
          .map((config) => getAiProviderPreset(config.provider, config.endpoint).label),
      ),
    ].sort();
    appSupportInfo.value = { ...info, databaseTypes, localDriverVersions, aiProviders };
  } catch (e: any) {
    appSupportInfo.value = appSupportInfo.value || fallbackAppSupportInfo();
    appSupportInfoError.value = e?.message || String(e);
  } finally {
    appSupportInfoLoading.value = false;
  }
}

async function copyAppSupportInfo() {
  if (!appSupportInfo.value) await refreshAppSupportInfo();
  if (!appSupportInfo.value) return;
  try {
    await copyToClipboard(formatAppSupportInfoForClipboard(appSupportInfo.value, appSupportInfoLabels.value));
    appSupportInfoCopied.value = true;
    window.setTimeout(() => {
      appSupportInfoCopied.value = false;
    }, 1500);
  } catch (e: any) {
    toast(t("grid.copyFailed", { message: e?.message || String(e) }), 5000);
  }
}

// --- Settings import / export (About page card) ---

function buildSettingsExportPayload(): string {
  return serializeSettingsTransfer(
    settingsStore.editorSettings,
    { appVersion: props.appVersion || appSupportInfo.value?.appVersion || undefined },
    {
      themeMode: themeMode.value,
      // On web the desktop store only holds defaults (the switches are hidden),
      // so exporting them would let a web-made file overwrite a desktop user's
      // real tray/close preferences on import.
      desktopSettings: isWeb ? undefined : pickTransferableDesktopSettings(settingsStore.desktopSettings),
    },
    isWeb ? { omitToolbarItemKeys: ["alwaysOnTop"] } : {},
  );
}

// "Apply and export": reuse the regular apply flow so validation, persistence
// and error toasts behave exactly like the footer Apply button. Returning null
// aborts the export while keeping the draft editable.
async function buildAppliedExportPayload(): Promise<string | null> {
  // persistSettings() silently no-ops while a blocker (shortcut conflicts,
  // invalid formatter config, row-limit conflict) is active — the footer Apply
  // button is disabled in that state. Abort the export instead of writing a
  // file that pretends the draft was applied.
  if (hasApplyBlocker.value) {
    toast(t("settings.settingsTransferApplyBlocked"), 5000);
    return null;
  }
  if (!(await applySettingsForResult())) return null;
  return buildSettingsExportPayload();
}

// Load validated imported values into the draft. Only the keys the file
// actually contains are written: in-progress edits the file does not cover —
// including state that a draft round-trip would drop, like a half-filled
// table-column template row that has no field name yet — keep their exact
// draft state. The base snapshot is untouched so everything stays unapplied
// until the user clicks Apply (or discards via the close flow).
function applyImportedEditorSettings(imported: EditorSettingsImportPatch) {
  const patch = editorSettingsDraftPatchFromSettings(imported);
  if (imported.toolbarItems !== undefined) {
    patch.toolbarItems = { ...editToolbarItems.value, ...imported.toolbarItems };
  }
  if (imported.toolbarItemOrder !== undefined) {
    patch.toolbarItemOrder = mergeToolbarItemOrder(editToolbarItemOrder.value, imported.toolbarItemOrder);
  }
  applyEditorSettingsKeysToRefs(patch as EditorSettingsDraft, Object.keys(patch) as EditorSettingsDraftKey[]);
  hasImportedSettingsPendingApply.value = true;
}

// Imported desktop preferences load into the same draft refs the settings
// switches use, so the footer Apply (and its unapplied-changes protection)
// covers them exactly like a manual toggle. The desktop section is skipped on
// web: those switches have no meaning there.
function applyImportedDesktopSettings(desktop: Partial<TransferableDesktopSettings>) {
  if (isWeb) return;
  if (desktop.show_tray_icon !== undefined) editShowTrayIcon.value = desktop.show_tray_icon;
  if (desktop.quit_on_close !== undefined) editQuitOnClose.value = desktop.quit_on_close;
  if (desktop.icon_theme !== undefined) editIconTheme.value = desktop.icon_theme;
  if (desktop.debug_logging_enabled !== undefined) editDebugLoggingEnabled.value = desktop.debug_logging_enabled;
  if (desktop.metadata_cache_max_memory_mb !== undefined) editMetadataCacheMaxMemoryMb.value = desktop.metadata_cache_max_memory_mb;
  if (desktop.duckdb_worker_process_isolation !== undefined) editDuckDbWorkerProcessIsolation.value = desktop.duckdb_worker_process_isolation;
  if (desktop.duckdb_worker_max_processes !== undefined) editDuckDbWorkerMaxProcesses.value = desktop.duckdb_worker_max_processes;
  if (desktop.sidebar_table_page_size !== undefined) editSidebarTablePageSize.value = desktop.sidebar_table_page_size;
}

// The app-wide theme mode has no draft state: it applies immediately through
// the same live path the theme buttons in the appearance tab use.
function applyImportedExtras(extras: SettingsTransferExtras) {
  if (extras.themeMode) setThemeMode(extras.themeMode);
  const desktopKeys = Object.keys(extras.desktopSettings ?? {}) as TransferableDesktopSettingsKey[];
  if (desktopKeys.length === 0) return;
  applyImportedDesktopSettings(extras.desktopSettings ?? {});
  hasImportedSettingsPendingApply.value = true;
}

// Categories whose draft values differ from the saved base AND are covered by
// the imported file — these draft changes will be replaced by the import.
function getDraftConflictCategories(imported: EditorSettingsImportPatch, extras?: SettingsTransferExtras): SettingsTransferCategoryId[] {
  const changedKeys = new Set(Object.keys(editorSettingsPatchFromDraft(currentEditorSettingsDraft(), editEditorSettingsBase.value)));
  const conflicts = new Set<SettingsTransferCategoryId>();
  for (const key of Object.keys(imported)) {
    const category = transferCategoryForKey(key);
    if (category && changedKeys.has(key)) conflicts.add(category);
  }
  if (extras?.desktopSettings && !isWeb && importedDesktopKeysTouchDraft(extras.desktopSettings)) conflicts.add("other");
  return sortTransferCategories(conflicts);
}

function importedDesktopKeysTouchDraft(desktop: Partial<TransferableDesktopSettings>): boolean {
  if (desktop.show_tray_icon !== undefined && editShowTrayIcon.value !== settingsStore.desktopSettings.show_tray_icon) return true;
  if (desktop.quit_on_close !== undefined && editQuitOnClose.value !== settingsStore.desktopSettings.quit_on_close) return true;
  if (desktop.icon_theme !== undefined && editIconTheme.value !== settingsStore.desktopSettings.icon_theme) return true;
  if (desktop.debug_logging_enabled !== undefined && editDebugLoggingEnabled.value !== settingsStore.desktopSettings.debug_logging_enabled) return true;
  if (desktop.metadata_cache_max_memory_mb !== undefined && editMetadataCacheMaxMemoryMb.value !== settingsStore.desktopSettings.metadata_cache_max_memory_mb) return true;
  if (desktop.duckdb_worker_process_isolation !== undefined && editDuckDbWorkerProcessIsolation.value !== settingsStore.desktopSettings.duckdb_worker_process_isolation) return true;
  if (desktop.duckdb_worker_max_processes !== undefined && editDuckDbWorkerMaxProcesses.value !== settingsStore.desktopSettings.duckdb_worker_max_processes) return true;
  if (desktop.sidebar_table_page_size !== undefined && editSidebarTablePageSize.value !== (settingsStore.desktopSettings.sidebar_table_page_size ?? DEFAULT_SIDEBAR_TABLE_PAGE_SIZE)) return true;
  return false;
}

function clearDebugLogs() {
  clearStoredDebugLogs();
  debugLogCopied.value = false;
  debugLogDownloaded.value = false;
}

async function exportDebugLogs() {
  const saved = await downloadDebugLogs();
  if (!saved) return;
  debugLogDownloaded.value = true;
  window.setTimeout(() => {
    debugLogDownloaded.value = false;
  }, 1500);
}

onMounted(() => {
  watchSettingsSearchNavigation();
  window.addEventListener("blur", modifierDoubleTapRecorder.reset);
  document.addEventListener("visibilitychange", modifierDoubleTapRecorder.reset);
  window.addEventListener("pointerdown", modifierDoubleTapRecorder.cancel, true);
  window.addEventListener("compositionstart", modifierDoubleTapRecorder.cancel, true);
  window.addEventListener("focus", onShortcutRecordingWindowFocus);
  window.addEventListener("blur", onShortcutRecordingWindowBlur);
  checkLayoutDescTruncation();
  initTruncationObservers();
  void checkBackgroundImageFileExists();
});

onUnmounted(() => {
  window.removeEventListener("blur", modifierDoubleTapRecorder.reset);
  document.removeEventListener("visibilitychange", modifierDoubleTapRecorder.reset);
  window.removeEventListener("pointerdown", modifierDoubleTapRecorder.cancel, true);
  window.removeEventListener("compositionstart", modifierDoubleTapRecorder.cancel, true);
  window.removeEventListener("focus", onShortcutRecordingWindowFocus);
  window.removeEventListener("blur", onShortcutRecordingWindowBlur);
  modifierDoubleTapRecorder.reset();
  clearThemePaletteOptionPreview();
  clearUiFontOptionPreview();
  restoreLocaleOptionPreview();
  cleanupTableColumnTemplatePointerDrag();
  cleanupTruncationObservers();
});

const oldPassword = ref("");
const newPassword = ref("");
const confirmNewPassword = ref("");
const changingPassword = ref(false);
const passwordMessage = ref("");
const passwordError = ref(false);

async function changePassword() {
  if (newPassword.value !== confirmNewPassword.value) {
    passwordMessage.value = t("auth.passwordMismatch");
    passwordError.value = true;
    return;
  }
  changingPassword.value = true;
  passwordMessage.value = "";
  try {
    const res = await fetch(apiUrl("/api/auth/change-password"), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        old_password: oldPassword.value,
        new_password: newPassword.value,
      }),
    });
    if (res.ok) {
      passwordMessage.value = t("auth.passwordChanged");
      passwordError.value = false;
      oldPassword.value = "";
      newPassword.value = "";
      confirmNewPassword.value = "";
    } else if (res.status === 401) {
      passwordMessage.value = t("auth.oldPasswordWrong");
      passwordError.value = true;
    } else {
      passwordMessage.value = t("auth.changePasswordFailed");
      passwordError.value = true;
    }
  } catch {
    passwordMessage.value = t("auth.connectFailed");
    passwordError.value = true;
  } finally {
    changingPassword.value = false;
  }
}
// ---------- CodeMirror preview ----------
const previewRef = ref<HTMLDivElement>();
const previewView = shallowRef<EditorViewType | null>(null);

interface PreviewSqlDiagnostic {
  from: number;
  to: number;
  message: string;
}

function getPreviewCustomThemeColors(): CustomThemeColors | undefined {
  if (editTheme.value !== "custom") return undefined;
  const activeTheme = editCustomThemes.value.find((t) => t.id === editActiveCustomThemeId.value);
  return activeTheme?.colors;
}

const previewSettings = computed<{
  fontFamily: string;
  fontSize: number;
  theme: EditorTheme;
  appAppearance: AppThemeAppearance;
  appPalette: AppThemePalette;
  customColors?: CustomThemeColors;
  showStatementRunButtons: boolean;
  showLineNumbers: boolean;
  showCurrentStatementFrame: boolean;
}>(() => ({
  fontFamily: editFontFamily.value,
  fontSize: editFontSize.value,
  theme: editTheme.value,
  appAppearance: isDark.value ? "dark" : "light",
  appPalette: themePalette.value,
  customColors: getPreviewCustomThemeColors(),
  showStatementRunButtons: editShowStatementRunButtons.value,
  showLineNumbers: editShowLineNumbers.value,
  showCurrentStatementFrame: editShowCurrentStatementFrame.value,
}));

const previewFontStyle = computed<Record<string, string>>(() => ({
  [EDITOR_FONT_SIZE_CSS_VAR]: `${editFontSize.value}px`,
  [EDITOR_FONT_FAMILY_CSS_VAR]: editFontFamily.value,
}));

const previewSqlNormal = `SELECT u.id, u.name
FROM users u
ORDER BY u.id LIMIT 5;

SELECT o.id, o.total
FROM orders o
WHERE o.total > 100;`;
const previewSqlWithSyntaxError = `SELECT u.id, u.name
FOM users u
ORDER BY u.id LIMIT 5;

SELECT o.id, o.total
FROM orders o
WHERE o.total > 100;`;

let fontThemeComp: import("@codemirror/state").Compartment | null = null;
let themeComp: import("@codemirror/state").Compartment | null = null;
let diagnosticComp: import("@codemirror/state").Compartment | null = null;
let previewRunGutterComp: import("@codemirror/state").Compartment | null = null;
let previewLineNumbersComp: import("@codemirror/state").Compartment | null = null;
let currentStatementFrameComp: import("@codemirror/state").Compartment | null = null;
let previewLineNumbersFactory: typeof import("@codemirror/view").lineNumbers | null = null;
let setPreviewDiagnosticsEffect: import("@codemirror/state").StateEffectType<PreviewSqlDiagnostic[]> | null = null;
let setPreviewRunHighlightEffect:
  | import("@codemirror/state").StateEffectType<{
      from: number;
      to: number;
    } | null>
  | null = null;
let editorViewModule: typeof import("@codemirror/view") | null = null;
let previewSqlDiagnostics: PreviewSqlDiagnostic[] = [];
let previewExecutableCache: ExecutableStatementRangeCache | null = null;
let previewRunHighlightRange: { from: number; to: number } | null = null;
let previewRunHighlightTimer: ReturnType<typeof setTimeout> | null = null;
let buildPreviewRunGutterExtension: () => import("@codemirror/state").Extension = () => [];

function currentPreviewSql(): string {
  return editSqlSemanticDiagnosticsEnabled.value ? previewSqlWithSyntaxError : previewSqlNormal;
}

function previewDiagnosticsForSql(sql: string): PreviewSqlDiagnostic[] {
  if (!editSqlSemanticDiagnosticsEnabled.value) return [];
  const from = sql.indexOf("FOM");
  return from >= 0 ? [{ from, to: from + 3, message: "Syntax error: expected FROM" }] : [];
}

function updatePreviewSqlDiagnostics() {
  const view = previewView.value;
  if (!view || !setPreviewDiagnosticsEffect) return;
  const nextSql = currentPreviewSql();
  const currentSql = view.state.doc.toString();
  previewSqlDiagnostics = previewDiagnosticsForSql(nextSql);
  const effects = setPreviewDiagnosticsEffect.of(previewSqlDiagnostics);
  if (currentSql === nextSql) {
    view.dispatch({ effects });
    return;
  }
  previewExecutableCache = null;
  view.dispatch({
    changes: { from: 0, to: currentSql.length, insert: nextSql },
    effects,
  });
}

function previewExecutableStatementRangeStartingAt(currentView: EditorViewType, lineFrom: number) {
  previewExecutableCache = executableStatementRangeCacheForDoc(previewExecutableCache, currentView.state.doc, "mysql");
  return executableStatementRangeStartingAt(previewExecutableCache, lineFrom);
}

function clearPreviewRunHighlight() {
  previewRunHighlightRange = null;
  if (previewView.value && setPreviewRunHighlightEffect) {
    previewView.value.dispatch({
      effects: setPreviewRunHighlightEffect.of(null),
    });
  }
}

function flashPreviewRunHighlight(range: { from: number; to: number }, event: Event) {
  previewRunHighlightRange = range;
  if (previewView.value && setPreviewRunHighlightEffect) {
    previewView.value.dispatch({
      effects: setPreviewRunHighlightEffect.of(range),
    });
  }
  if (event.target instanceof Element) {
    const marker = event.target.closest(".cm-run-statement-marker");
    marker?.classList.add("cm-run-statement-marker--executed");
    window.setTimeout(() => marker?.classList.remove("cm-run-statement-marker--executed"), 650);
  }
  if (previewRunHighlightTimer) clearTimeout(previewRunHighlightTimer);
  previewRunHighlightTimer = window.setTimeout(() => {
    previewRunHighlightTimer = null;
    clearPreviewRunHighlight();
  }, 650);
}

function handlePreviewRunGutterMouseDown(currentView: EditorViewType, line: { from: number; to: number }, event: Event): boolean {
  if (!(event instanceof MouseEvent) || event.button !== 0) return false;
  const statementRange = previewExecutableStatementRangeStartingAt(currentView, line.from);
  if (!statementRange) return false;
  event.preventDefault();
  event.stopPropagation();
  flashPreviewRunHighlight({ from: statementRange.from, to: statementRange.to }, event);
  currentView.focus();
  return true;
}

function buildPreviewCurrentStatementFrameExtension(viewModule: Pick<typeof import("@codemirror/view"), "EditorView" | "layer" | "RectangleMarker">, enabled: boolean) {
  if (!enabled) return [];
  const { EditorView } = viewModule;
  const frameTheme = EditorView.baseTheme({
    ".cm-db-currentStatementFrameLayer": {
      pointerEvents: "none",
    },
    ".cm-db-currentStatementFrame": {
      boxSizing: "border-box",
      border: "1px solid rgb(34 197 94 / 0.75)",
      borderRadius: "2px",
      pointerEvents: "none",
    },
  });
  const frameLayer = currentStatementFrameLayer({ layer: viewModule.layer, RectangleMarker: viewModule.RectangleMarker }, (view) => {
    if (view.state.selection.ranges.some((range) => !range.empty)) return null;
    const range = currentExecutableStatementRange(view.state.doc.toString(), view.state.selection.main.head, "mysql");
    if (!range) return null;
    return { from: range.from, to: previewCurrentStatementFrameTo(view, range) };
  });

  return [frameLayer, frameTheme];
}

function previewCurrentStatementFrameTo(view: import("@codemirror/view").EditorView, range: SqlTextRange): number {
  return currentStatementFrameRangeTo(view.state.doc, range);
}

function buildPreviewLineNumbersExtension(enabled: boolean) {
  return buildQueryEditorLineNumbersExtension(previewLineNumbersFactory, enabled, {
    domEventHandlers: {},
  });
}

watch(
  [previewSettings, editCustomThemes, editActiveCustomThemeId],
  async ([ss]) => {
    if (!previewView.value || !fontThemeComp || !themeComp || !previewLineNumbersComp || !editorViewModule) return;

    const currentPreviewView = previewView.value;
    const currentFontThemeComp = fontThemeComp;
    const currentThemeComp = themeComp;
    const currentPreviewLineNumbersComp = previewLineNumbersComp;
    const currentPreviewRunGutterComp = previewRunGutterComp;
    const currentPreviewStatementFrameComp = currentStatementFrameComp;
    const currentEditorViewModule = editorViewModule;

    const themeExt = await loadEditorTheme(ss.theme, ss.appAppearance, ss.customColors, ss.appPalette);
    if (
      previewView.value !== currentPreviewView ||
      fontThemeComp !== currentFontThemeComp ||
      themeComp !== currentThemeComp ||
      previewLineNumbersComp !== currentPreviewLineNumbersComp ||
      previewRunGutterComp !== currentPreviewRunGutterComp ||
      currentStatementFrameComp !== currentPreviewStatementFrameComp ||
      editorViewModule !== currentEditorViewModule
    ) {
      return;
    }

    currentPreviewView.dispatch({
      effects: [
        currentThemeComp.reconfigure(themeExt),
        currentFontThemeComp.reconfigure(editorFontTheme(currentEditorViewModule.EditorView, ss.fontSize, ss.fontFamily)),
        currentPreviewLineNumbersComp.reconfigure(buildPreviewLineNumbersExtension(ss.showLineNumbers)),
        ...(currentPreviewRunGutterComp ? [currentPreviewRunGutterComp.reconfigure(buildPreviewRunGutterExtension())] : []),
        ...(currentPreviewStatementFrameComp ? [currentPreviewStatementFrameComp.reconfigure(buildPreviewCurrentStatementFrameExtension(currentEditorViewModule, ss.showCurrentStatementFrame))] : []),
      ],
    });
  },
  { deep: true },
);

watch([editFontFamily, editFontSize], () => {
  previewView.value?.requestMeasure();
});

watch(editSqlSemanticDiagnosticsEnabled, () => {
  updatePreviewSqlDiagnostics();
});

let previewInitialized = false;

function cleanupPreviewEditor() {
  previewView.value?.destroy();
  previewView.value = null;
  previewInitialized = false;
  fontThemeComp = null;
  themeComp = null;
  diagnosticComp = null;
  previewRunGutterComp = null;
  previewLineNumbersComp = null;
  currentStatementFrameComp = null;
  previewLineNumbersFactory = null;
  setPreviewDiagnosticsEffect = null;
  setPreviewRunHighlightEffect = null;
  editorViewModule = null;
  previewSqlDiagnostics = [];
  previewExecutableCache = null;
  previewRunHighlightRange = null;
  buildPreviewRunGutterExtension = () => [];
  if (previewRunHighlightTimer) {
    clearTimeout(previewRunHighlightTimer);
    previewRunHighlightTimer = null;
  }
}

watch(activeSettingsTab, (tab) => {
  if (tab !== "editor" && previewView.value) {
    cleanupPreviewEditor();
  }
});

watch(previewRef, async (el) => {
  if (!el) {
    cleanupPreviewEditor();
    return;
  }
  if (previewInitialized) return;
  previewInitialized = true;
  if (previewView.value) return;
  const previewHost = el;

  const [{ EditorView, Decoration, ViewPlugin, gutter, GutterMarker, layer, RectangleMarker, lineNumbers, highlightActiveLineGutter }, { EditorState, Compartment, StateEffect, StateField }, { sql, MySQL }, { basicSetup }] = await Promise.all([
    import("@codemirror/view"),
    import("@codemirror/state"),
    import("@codemirror/lang-sql"),
    import("codemirror"),
  ]);

  if (!previewInitialized || previewRef.value !== previewHost) return;

  editorViewModule = {
    Decoration,
    EditorView,
    ViewPlugin,
    layer,
    RectangleMarker,
  } as typeof import("@codemirror/view");
  previewLineNumbersFactory = lineNumbers;
  fontThemeComp = new Compartment();
  themeComp = new Compartment();
  diagnosticComp = new Compartment();
  previewRunGutterComp = new Compartment();
  previewLineNumbersComp = new Compartment();
  currentStatementFrameComp = new Compartment();
  setPreviewDiagnosticsEffect = StateEffect.define<PreviewSqlDiagnostic[]>();
  setPreviewRunHighlightEffect = StateEffect.define<{
    from: number;
    to: number;
  } | null>();
  previewSqlDiagnostics = previewDiagnosticsForSql(currentPreviewSql());

  const ss = previewSettings.value;
  const themeExt = await loadEditorTheme(ss.theme, ss.appAppearance, ss.customColors, ss.appPalette);
  if (!previewInitialized || previewRef.value !== previewHost) return;
  const previewBasicSetup = (basicSetup as readonly import("@codemirror/state").Extension[]).slice(2);
  const diagnosticTheme = EditorView.baseTheme({
    ".cm-settings-preview-sql-error": {
      textDecoration: "underline wavy var(--destructive)",
      textUnderlineOffset: "3px",
    },
  });
  const buildPreviewDiagnosticExtension = () => {
    const diagnosticEffect = setPreviewDiagnosticsEffect;
    const buildDecorations = () =>
      Decoration.set(
        previewSqlDiagnostics.map((diagnostic) =>
          Decoration.mark({
            class: "cm-settings-preview-sql-error",
            attributes: { title: diagnostic.message },
          }).range(diagnostic.from, diagnostic.to),
        ),
        true,
      );

    const field = StateField.define({
      create: buildDecorations,
      update(value, transaction) {
        const diagnosticsChanged = !!diagnosticEffect && transaction.effects.some((effect) => effect.is(diagnosticEffect));
        return transaction.docChanged || diagnosticsChanged ? buildDecorations() : value;
      },
      provide: (field) => EditorView.decorations.from(field),
    });

    return [field, diagnosticTheme];
  };

  class PreviewRunStatementGutterMarker extends GutterMarker {
    toDOM() {
      return createRunStatementButtonDom(t("settings.previewStatementRunButton"));
    }
  }

  const previewRunMarker = new PreviewRunStatementGutterMarker();
  buildPreviewRunGutterExtension = () =>
    editShowStatementRunButtons.value
      ? gutter({
          class: "cm-run-statement-gutter",
          lineMarker(currentView, line) {
            return previewExecutableStatementRangeStartingAt(currentView, line.from) ? previewRunMarker : null;
          },
          domEventHandlers: {
            mousedown: handlePreviewRunGutterMouseDown,
          },
        })
      : [];

  const buildPreviewRunHighlightExtension = () => {
    const highlightEffect = setPreviewRunHighlightEffect;
    const buildDecorations = () =>
      previewRunHighlightRange
        ? Decoration.set(
            [
              Decoration.mark({
                class: "cm-settings-preview-run-highlight",
              }).range(previewRunHighlightRange.from, previewRunHighlightRange.to),
            ],
            true,
          )
        : Decoration.none;
    const field = StateField.define({
      create: buildDecorations,
      update(value, transaction) {
        const highlightChanged = !!highlightEffect && transaction.effects.some((effect) => effect.is(highlightEffect));
        return transaction.docChanged || highlightChanged ? buildDecorations() : value;
      },
      provide: (field) => EditorView.decorations.from(field),
    });
    return field;
  };

  const state = EditorState.create({
    doc: currentPreviewSql(),
    extensions: [
      previewLineNumbersComp.of(buildPreviewLineNumbersExtension(ss.showLineNumbers)),
      highlightActiveLineGutter(),
      previewBasicSetup,
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      EditorView.contentAttributes.of({ tabindex: "0" }),
      sql({ dialect: MySQL }),
      themeComp.of(themeExt),
      fontThemeComp.of(editorFontTheme(EditorView, ss.fontSize, ss.fontFamily)),
      previewRunGutterComp.of(buildPreviewRunGutterExtension()),
      currentStatementFrameComp.of(buildPreviewCurrentStatementFrameExtension(editorViewModule, ss.showCurrentStatementFrame)),
      diagnosticComp.of(buildPreviewDiagnosticExtension()),
      buildPreviewRunHighlightExtension(),
    ],
  });

  previewView.value = new EditorView({ state, parent: previewHost });
});

watch(
  () => settingsVisible.value,
  (open) => {
    if (!open) cleanupPreviewEditor();
  },
);

onUnmounted(() => {
  cleanupPreviewEditor();
  resetSettingsSearchState();
});
</script>

<template>
  <component :is="settingsRootComponent" v-bind="settingsRootProps" :class="settingsRootClass" @update:open="onSettingsRootOpenChange">
    <component :is="settingsContentComponent" :class="settingsContentClass">
      <DialogHeader>
        <component :is="settingsTitleComponent" class="flex items-center gap-2 text-base leading-none font-medium cn-font-heading">
          <Settings class="h-4 w-4" />
          {{ t("settings.title") }}
        </component>
      </DialogHeader>

      <div class="settings-layout flex min-h-0 flex-1 flex-col gap-3 overflow-visible lg:flex-row">
        <nav class="settingsCategoryNav settings-category-nav flex min-h-0 shrink-0 gap-1 overflow-x-auto border-b pb-3 lg:w-52 lg:flex-col lg:overflow-x-hidden lg:overflow-y-auto lg:border-b-0 lg:border-r lg:pb-0 lg:pr-3">
          <button v-for="category in settingsCategoryNav" :key="category.value" type="button" :class="settingsCategoryButton(category.value)" @click="onSettingsCategoryClick(category.value)">
            {{ category.label }}
          </button>
        </nav>

        <div class="min-w-0 min-h-0 flex-1 overflow-visible pl-1 pr-0 flex flex-col">
          <div class="shrink-0 px-2 pt-1 pb-3">
            <div ref="settingsSearchInputContainerRef" class="relative">
              <Search class="pointer-events-none absolute top-1/2 left-4 z-10 h-4 w-4 -translate-y-1/2 text-muted-foreground" />
              <Input
                data-settings-global-search
                v-model="settingsSearchQuery"
                type="search"
                autocomplete="off"
                role="combobox"
                :aria-label="t('settings.searchSettings')"
                :aria-expanded="settingsSearchVisible ? 'true' : 'false'"
                aria-controls="settings-search-results"
                :aria-activedescendant="settingsSearchVisible && settingsSearchResults.length ? `settings-search-result-${settingsSearchResults[settingsSearchActiveIndex]?.id}` : undefined"
                :placeholder="t('settings.searchSettings')"
                class="h-11 w-full rounded-xl border-border bg-muted/30 pr-10 pl-11 text-sm shadow-none hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-inset focus-visible:border-primary focus-visible:bg-background"
                @focus="settingsSearchOpen = Boolean(settingsSearchQuery.trim())"
                @keydown="onSettingsSearchKeydown"
              />
              <button v-if="settingsSearchQuery" type="button" class="absolute top-1/2 right-2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground" :aria-label="t('settings.clearSettingsSearch')" @click="exitSettingsSearch">
                <X class="h-4 w-4" />
              </button>
            </div>
          </div>
          <div v-if="activeSettingsTab === 'editor' && !settingsSearchVisible" class="settings-editor-live-preview min-h-0 shrink overflow-hidden px-1 pr-2" data-editor-live-preview>
            <div class="space-y-2 py-2">
              <Label>{{ t("settings.preview") }}</Label>
              <div class="settings-editor-live-preview-surface rounded-md border max-w-full" :class="editTheme === 'vscode-light' || editTheme === 'duotone-light' || editTheme === 'xcode' ? 'border-border' : 'border-border/50'">
                <div ref="previewRef" :style="{ minWidth: '100%', ...previewFontStyle }" />
              </div>
              <p v-if="editSqlSemanticDiagnosticsEnabled" class="text-xs text-muted-foreground">
                {{ t("settings.previewSyntaxErrorHint") }}
              </p>
            </div>
          </div>
          <div v-if="settingsSearchVisible" id="settings-search-results" role="listbox" :aria-label="t('settings.searchSettingsResults')" class="min-h-0 flex-1 overflow-y-auto px-1 pr-2">
            <div class="mx-auto w-full max-w-3xl pb-4">
              <button type="button" class="mb-4 inline-flex items-center gap-1.5 rounded-md px-1 py-1 text-sm text-muted-foreground transition-colors hover:text-foreground" @click="exitSettingsSearch">
                <ArrowLeft class="h-4 w-4" />
                {{ t("settings.exitSettingsSearch") }}
              </button>
              <div v-if="settingsSearchResults.length === 0" class="rounded-xl border border-dashed px-4 py-12 text-center text-sm text-muted-foreground">
                {{ t("settings.searchSettingsNoResults") }}
              </div>
              <div v-for="group in settingsSearchResultGroups" :key="group.category" class="mb-6 last:mb-0">
                <div class="mb-2 flex items-center gap-2 px-1 text-sm font-medium text-muted-foreground">
                  <span class="flex h-7 w-7 items-center justify-center rounded-md border bg-muted/40">
                    <Settings class="h-4 w-4" />
                  </span>
                  {{ group.categoryLabel }}
                </div>
                <div class="overflow-hidden rounded-xl border bg-card p-1 shadow-sm">
                  <button
                    v-for="result in group.results"
                    :id="`settings-search-result-${result.id}`"
                    :key="result.id"
                    type="button"
                    role="option"
                    :aria-selected="result.id === settingsSearchResults[settingsSearchActiveIndex]?.id"
                    :class="['flex w-full flex-col gap-1 rounded-lg px-3 py-3 text-left outline-none transition-colors sm:px-4', result.id === settingsSearchResults[settingsSearchActiveIndex]?.id ? 'bg-accent text-accent-foreground' : 'hover:bg-muted/70']"
                    @mousedown.prevent
                    @click="void selectSettingsSearchResult(result)"
                  >
                    <span class="text-sm font-medium">{{ result.title }}</span>
                    <span v-if="result.description" class="line-clamp-2 text-xs text-muted-foreground">{{ result.description }}</span>
                  </button>
                </div>
              </div>
            </div>
          </div>
          <div v-else ref="settingsContentScrollRef" class="min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-1 pr-6 -mr-4">
            <section v-if="activeSettingsTab === 'editor'" data-settings-search-id="editor" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('editor')]">
              <div class="grid gap-4 md:grid-cols-[1fr_auto]">
                <!-- Font Family -->
                <div class="space-y-2 min-w-0">
                  <Label>{{ t("settings.fontFamily") }}</Label>
                  <SearchableSelect
                    :model-value="editFontFamily"
                    :options="systemFontOptions"
                    :placeholder="t('settings.selectFont')"
                    :search-placeholder="t('settings.searchFont')"
                    :empty-text="t('settings.noFontsFound')"
                    :loading-text="t('settings.loadingFonts')"
                    allow-custom
                    :display-name="displayFontFamily"
                    :normalize-custom="normalizeCustomFontFamilyInput"
                    :trigger-class="fontSearchTriggerClass"
                    :trigger-icon-class="fontSearchTriggerIconClass"
                    content-class="w-[var(--reka-popover-trigger-width)] min-w-[260px]"
                    @update:model-value="onFontFamilyChange"
                    @update:open="(open: boolean) => open && loadSystemFontOptions()"
                  >
                    <template #trigger-label="{ label, loading }">
                      <span class="truncate" :style="{ fontFamily: editFontFamily }">
                        {{ loading ? t("settings.loadingFonts") : label }}
                      </span>
                    </template>
                    <template #option-label="{ option, label }">
                      <span class="truncate" :style="fontOptionStyle(option)">{{ label }}</span>
                    </template>
                    <template #custom-option-label="{ value }">
                      <span class="truncate" :style="{ fontFamily: value }">
                        {{
                          t("settings.useCustomFont", {
                            font: readableFontFamily(value),
                          })
                        }}
                      </span>
                    </template>
                  </SearchableSelect>
                </div>

                <!-- Theme + Custom Theme Button -->
                <div data-settings-search-id="editor-theme" class="flex gap-2 items-end">
                  <div class="space-y-2">
                    <Label>{{ t("settings.theme") }}</Label>
                    <Select :model-value="themeSelectValue" @update:model-value="onThemeChange">
                      <SelectTrigger class="min-w-[80px] max-w-[200px]">
                        <SelectValue :placeholder="t('settings.selectTheme')" />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem v-for="theme in themeSelectOptions" :key="theme.value" :value="theme.value">
                          <div class="flex items-center gap-2">
                            <span class="h-3 w-3 rounded-full border" :class="theme.dark ? 'bg-foreground border-foreground/20' : 'bg-muted-foreground/30 border-muted-foreground/40'" />
                            {{ theme.label }}
                          </div>
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <Button v-if="editTheme === 'custom'" variant="outline" class="h-9 w-auto px-4" @click="showThemeCustomizer = true">
                    <Settings class="mr-2 h-4 w-4" />
                    {{ t("settings.customThemeConfigure") }}
                  </Button>
                </div>
              </div>

              <!-- Font Size -->
              <div class="space-y-2">
                <div class="flex items-center justify-between">
                  <Label>{{ t("settings.fontSize") }}</Label>
                  <span class="text-xs text-muted-foreground tabular-nums">{{ editFontSize }}px</span>
                </div>
                <input type="range" min="10" max="24" step="1" :value="editFontSize" @input="editFontSize = Number(($event.target as HTMLInputElement).value)" class="w-full accent-primary" />
                <div class="flex items-center gap-2 text-xs text-muted-foreground">
                  <span>10px</span>
                  <span class="flex-1 border-b border-dashed border-muted-foreground/30" />
                  <span>24px</span>
                </div>
              </div>

              <div class="grid grid-cols-2 gap-2 lg:grid-cols-4" data-editor-preview-controls>
                <div class="settings-item flex min-w-0 items-center justify-between gap-2 rounded-md border bg-muted/20 px-2 py-1.5">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label for="editor-show-statement-run-buttons" class="truncate text-xs">{{ t("settings.showStatementRunButtons") }}</Label>
                    <HelpTooltip :label="t('settings.showStatementRunButtons')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      {{ t("settings.showStatementRunButtonsDescription") }}
                    </HelpTooltip>
                  </div>
                  <Switch id="editor-show-statement-run-buttons" v-model="editShowStatementRunButtons" size="sm" />
                </div>

                <div class="settings-item flex min-w-0 items-center justify-between gap-2 rounded-md border bg-muted/20 px-2 py-1.5">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label for="editor-show-line-numbers" class="truncate text-xs">{{ t("settings.showLineNumbers") }}</Label>
                    <HelpTooltip :label="t('settings.showLineNumbers')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      {{ t("settings.showLineNumbersDescription") }}
                    </HelpTooltip>
                  </div>
                  <Switch id="editor-show-line-numbers" v-model="editShowLineNumbers" size="sm" />
                </div>

                <div class="settings-item flex min-w-0 items-center justify-between gap-2 rounded-md border bg-muted/20 px-2 py-1.5">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label for="editor-show-current-statement-frame" class="truncate text-xs">{{ t("settings.showCurrentStatementFrame") }}</Label>
                    <HelpTooltip :label="t('settings.showCurrentStatementFrame')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      {{ t("settings.showCurrentStatementFrameDescription") }}
                    </HelpTooltip>
                  </div>
                  <Switch id="editor-show-current-statement-frame" v-model="editShowCurrentStatementFrame" size="sm" />
                </div>

                <div class="settings-item flex min-w-0 items-center justify-between gap-2 rounded-md border bg-muted/20 px-2 py-1.5">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label for="editor-sql-semantic-diagnostics" class="truncate text-xs">{{ t("settings.sqlSemanticDiagnosticsEnabled") }}</Label>
                    <HelpTooltip :label="t('settings.sqlSemanticDiagnosticsEnabled')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      {{ t("settings.sqlSemanticDiagnosticsEnabledDescription") }}
                    </HelpTooltip>
                  </div>
                  <Switch id="editor-sql-semantic-diagnostics" :model-value="editSqlSemanticDiagnosticsEnabled" size="sm" @update:model-value="onSqlSemanticDiagnosticsEnabledChange" />
                </div>

                <div class="settings-item flex min-w-0 items-center justify-between gap-2 rounded-md border bg-muted/20 px-2 py-1.5">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label for="editor-show-table-ddl-hover-preview" class="truncate text-xs">{{ t("settings.showTableDdlHoverPreview") }}</Label>
                    <HelpTooltip :label="t('settings.showTableDdlHoverPreview')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      {{ t("settings.showTableDdlHoverPreviewDescription") }}
                    </HelpTooltip>
                  </div>
                  <Switch id="editor-show-table-ddl-hover-preview" v-model="editShowTableDdlHoverPreview" size="sm" />
                </div>
              </div>

              <Separator />

              <div class="grid gap-4 md:grid-cols-2" data-editor-execution-settings>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-execute-mode>
                  <div class="min-w-0 space-y-1">
                    <Label>{{ executeModeLabel }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ executeModeDescription }}
                    </p>
                  </div>
                  <Select :model-value="editExecuteMode" @update:model-value="onExecuteModeChange">
                    <SelectTrigger class="h-8 w-48 shrink-0">
                      <SelectValue :placeholder="executeModeLabel" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">{{ t("settings.executeModeAll") }}</SelectItem>
                      <SelectItem value="current">{{ t("settings.executeModeCurrent") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-table-hover-lookup-mode>
                  <div class="min-w-0 space-y-1">
                    <Label>{{ t("settings.tableHoverLookupMode") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ tableHoverLookupModeDescription }}
                    </p>
                  </div>
                  <Select :model-value="editTableHoverLookupMode" @update:model-value="onTableHoverLookupModeChange">
                    <SelectTrigger class="h-8 w-48 shrink-0">
                      <SelectValue :placeholder="t('settings.tableHoverLookupMode')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="current">{{ t("settings.tableHoverLookupModeCurrent") }}</SelectItem>
                      <SelectItem value="fallback">{{ t("settings.tableHoverLookupModeFallback") }}</SelectItem>
                      <SelectItem value="always">{{ t("settings.tableHoverLookupModeAlways") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-default-transaction-mode>
                  <div class="min-w-0 space-y-1">
                    <Label for="editor-default-transaction-mode">{{ t("settings.defaultTransactionMode") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.defaultTransactionModeDescription") }}
                    </p>
                  </div>
                  <Select :model-value="editDefaultTransactionMode" @update:model-value="onDefaultTransactionModeChange">
                    <SelectTrigger id="editor-default-transaction-mode" class="h-8 w-48 shrink-0">
                      <SelectValue :placeholder="t('settings.defaultTransactionMode')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="auto">{{ t("settings.defaultTransactionModeAuto") }}</SelectItem>
                      <SelectItem value="manual">{{ t("settings.defaultTransactionModeManual") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-keep-explicit-transaction>
                  <div class="min-w-0 space-y-1">
                    <Label for="editor-keep-explicit-transaction">{{ t("settings.keepExplicitTransactionInAutoCommit") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.keepExplicitTransactionInAutoCommitDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-keep-explicit-transaction" v-model="editKeepExplicitTransactionInAutoCommit" class="mt-0.5 shrink-0" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" :class="{ 'opacity-50': editExecuteMode !== 'current' }">
                  <div class="space-y-1">
                    <Label for="editor-execute-all-on-blank-line">{{ t("settings.executeAllOnBlankLine") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.executeAllOnBlankLineDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-execute-all-on-blank-line" v-model="editExecuteAllOnBlankLine" :disabled="editExecuteMode !== 'current'" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-show-execution-target-picker">{{ t("settings.showExecutionTargetPicker") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showExecutionTargetPickerDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-show-execution-target-picker" v-model="editShowExecutionTargetPicker" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-locate-cursor-on-gutter-execute">{{ t("settings.locateCursorOnGutterExecute") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.locateCursorOnGutterExecuteDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-locate-cursor-on-gutter-execute" v-model="editLocateCursorOnGutterExecute" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-confirm-dangerous-sql">{{ t("settings.confirmDangerousSqlExecution") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.confirmDangerousSqlExecutionDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-confirm-dangerous-sql" v-model="editConfirmDangerousSqlExecution" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-continue-on-error">{{ t("settings.continueOnErrorOnBatch") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.continueOnErrorOnBatchDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-continue-on-error" v-model="editContinueOnErrorOnBatch" class="mt-0.5" />
                </div>

                <!-- 全局连接超时（秒）：连接编辑对话框「全局」档读取的就是这个值（#13233） -->
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-global-connect-timeout>
                  <div class="min-w-0 space-y-1">
                    <Label for="editor-global-connect-timeout">{{ t("connection.connectTimeout") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("connection.globalConnectTimeoutHint") }}
                    </p>
                  </div>
                  <Input id="editor-global-connect-timeout" v-model.number="editGlobalConnectTimeoutSecs" type="number" min="1" :max="MAX_CONNECT_TIMEOUT_SECS" step="1" class="h-8 w-24 shrink-0 text-right" />
                </div>

                <!-- 全局查询超时（秒）：0 表示不限制，与连接编辑对话框「全局」档口径一致（#13233） -->
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2" data-editor-global-query-timeout>
                  <div class="min-w-0 space-y-1">
                    <Label for="editor-global-query-timeout">{{ t("connection.queryTimeout") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("connection.globalQueryTimeoutHint") }}
                    </p>
                  </div>
                  <Input id="editor-global-query-timeout" v-model.number="editGlobalQueryTimeoutSecs" type="number" min="0" :max="MAX_QUERY_TIMEOUT_SECS" step="1" class="h-8 w-24 shrink-0 text-right" />
                </div>
              </div>

              <Separator />

              <div class="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]" data-editor-sql-completion-settings>
                <div class="settings-item flex items-start justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" data-editor-completion-trigger-mode>
                  <div class="min-w-0 space-y-1">
                    <Label>{{ t("settings.completionTriggerMode") }}</Label>
                    <p class="text-xs leading-tight text-muted-foreground">
                      {{ completionTriggerModeDescription }}
                    </p>
                  </div>
                  <Select :model-value="editCompletionTriggerMode" @update:model-value="onCompletionTriggerModeChange">
                    <SelectTrigger class="h-8 w-44 shrink-0">
                      <SelectValue :placeholder="t('settings.completionTriggerMode')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="manual">{{ t("settings.completionTriggerModeManual") }}</SelectItem>
                      <SelectItem value="require-prefix">{{ t("settings.completionTriggerModeRequirePrefix") }}</SelectItem>
                      <SelectItem value="positional">{{ t("settings.completionTriggerModePositional") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-start justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" data-editor-completion-match-mode>
                  <div class="min-w-0 space-y-1">
                    <Label>{{ t("settings.completionMatchMode") }}</Label>
                    <p class="text-xs leading-tight text-muted-foreground">
                      {{ completionMatchModeDescription }}
                    </p>
                  </div>
                  <Select :model-value="editCompletionMatchMode" @update:model-value="onCompletionMatchModeChange">
                    <SelectTrigger class="h-8 w-44 shrink-0">
                      <SelectValue :placeholder="t('settings.completionMatchMode')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="contains">{{ t("settings.completionMatchModeContains") }}</SelectItem>
                      <SelectItem value="fuzzy">{{ t("settings.completionMatchModeFuzzy") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="space-y-2 md:col-span-2" data-editor-excluded-completion-items>
                  <Label for="editor-excluded-completion-items">{{ t("settings.excludedCompletionItems") }}</Label>
                  <textarea
                    id="editor-excluded-completion-items"
                    v-model="editExcludedCompletionItems"
                    class="min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm outline-none transition-colors placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                    :placeholder="t('settings.excludedCompletionItemsPlaceholder')"
                  />
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.excludedCompletionItemsDescription") }}
                  </p>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-select-first-completion-on-open">{{ t("settings.selectFirstCompletionOnOpen") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.selectFirstCompletionOnOpenDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-select-first-completion-on-open" v-model="editSelectFirstCompletionOnOpen" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-completion-auto-activation-delay">{{ t("settings.completionAutoActivationDelay") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.completionAutoActivationDelayDescription") }}
                    </p>
                  </div>
                  <Input
                    id="editor-completion-auto-activation-delay"
                    type="number"
                    inputmode="numeric"
                    class="h-7 w-24 px-2 text-left text-xs tabular-nums"
                    :min="MIN_COMPLETION_AUTO_ACTIVATION_DELAY_MS"
                    :max="MAX_COMPLETION_AUTO_ACTIVATION_DELAY_MS"
                    v-model="editCompletionAutoActivationDelayMs"
                    @blur="commitCompletionAutoActivationDelayInput"
                  />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-auto-close-brackets">{{ t("settings.autoCloseBrackets") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.autoCloseBracketsDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-auto-close-brackets" v-model="editAutoCloseBrackets" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-restore-sql-from-source-paste">{{ t("settings.restoreSqlFromSourcePaste") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.restoreSqlFromSourcePasteDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-restore-sql-from-source-paste" v-model="editRestoreSqlFromSourcePasteEnabled" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-insert-space-after-completion">{{ t("settings.insertSpaceAfterCompletion") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.insertSpaceAfterCompletionDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-insert-space-after-completion" v-model="editInsertSpaceAfterCompletion" class="mt-0.5" />
                </div>

                <div v-if="showSqlServerSpaceConfirmsCompletion" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-sqlserver-space-confirms-completion">{{ t("settings.sqlServerSpaceConfirmsCompletion") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.sqlServerSpaceConfirmsCompletionDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-sqlserver-space-confirms-completion" v-model="editSqlServerSpaceConfirmsCompletion" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-function-completion-include-params">{{ t("settings.functionCompletionIncludeParams") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.functionCompletionIncludeParamsDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-function-completion-include-params" v-model="editFunctionCompletionIncludeParams" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-sequence-completion-enabled">{{ t("settings.sequenceCompletionEnabled") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.sequenceCompletionEnabledDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-sequence-completion-enabled" v-model="editSequenceCompletionEnabled" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-sort-completion-columns-alphabetically">{{ t("settings.sortCompletionColumnsAlphabetically") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.sortCompletionColumnsAlphabeticallyDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-sort-completion-columns-alphabetically" v-model="editSortCompletionColumnsAlphabetically" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-auto-alias-tables">{{ t("settings.autoAliasTables") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.autoAliasTablesDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-auto-alias-tables" v-model="editAutoAliasTables" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-qualify-column-completions">{{ t("settings.qualifyColumnCompletions") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.qualifyColumnCompletionsDescription") }}</p>
                  </div>
                  <Switch id="editor-qualify-column-completions" v-model="editQualifyColumnCompletions" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-batch-column-selection-include-comments">{{ t("settings.batchColumnSelectionIncludeComments") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.batchColumnSelectionIncludeCommentsDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-batch-column-selection-include-comments" v-model="editBatchColumnSelectionIncludeComments" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-start justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" data-editor-table-completion-schema-qualification>
                  <div class="min-w-0 space-y-1">
                    <Label>{{ t("settings.tableCompletionSchemaQualification") }}</Label>
                    <p class="text-xs leading-tight text-muted-foreground">
                      {{ tableCompletionSchemaQualificationDescription }}
                    </p>
                  </div>
                  <Select :model-value="editTableCompletionSchemaQualification" @update:model-value="onTableCompletionSchemaQualificationChange">
                    <SelectTrigger class="h-8 w-44 shrink-0">
                      <SelectValue :placeholder="t('settings.tableCompletionSchemaQualification')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="never">{{ t("settings.tableCompletionSchemaQualificationNever") }}</SelectItem>
                      <SelectItem value="collision">{{ t("settings.tableCompletionSchemaQualificationCollision") }}</SelectItem>
                      <SelectItem value="always">{{ t("settings.tableCompletionSchemaQualificationAlways") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
              </div>

              <Separator />

              <div class="grid gap-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]" data-editor-other-settings>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-show-insert-value-hints">{{ t("settings.showInsertValueHints") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showInsertValueHintsDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-show-insert-value-hints" v-model="editShowInsertValueHints" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-show-connection-group-path">{{ t("settings.showConnectionGroupPath") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showConnectionGroupPathDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-show-connection-group-path" v-model="editShowConnectionGroupPath" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-show-whitespace">{{ t("settings.showWhitespace") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showWhitespaceDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-show-whitespace" v-model="editShowWhitespace" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-word-wrap">{{ t("settings.wordWrap") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.wordWrapDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-word-wrap" v-model="editWordWrap" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-ddl-open-mode">{{ t("settings.ddlOpenMode") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.ddlOpenModeDescription") }}</p>
                  </div>
                  <Select :model-value="editDdlOpenMode" @update:model-value="setDdlOpenMode">
                    <SelectTrigger id="editor-ddl-open-mode" class="h-8 w-36 shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="dialog">{{ t("settings.ddlOpenModeDialog") }}</SelectItem>
                      <SelectItem value="tab">{{ t("settings.ddlOpenModeTab") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-double-click-string">{{ t("settings.doubleClickStringSelectionMode") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.doubleClickStringSelectionModeDescription") }}</p>
                  </div>
                  <Select :model-value="editDoubleClickStringSelectionMode" @update:model-value="setDoubleClickStringSelectionMode">
                    <!-- The option labels are long in several languages; let the trigger hug its value
                         (bounded) instead of clipping it at a fixed width. -->
                    <SelectTrigger id="editor-double-click-string" class="h-8 min-w-36 max-w-[13rem] shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="content">{{ t("settings.doubleClickStringSelectionModeContent") }}</SelectItem>
                      <SelectItem value="word">{{ t("settings.doubleClickStringSelectionModeWord") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-vim-mode">{{ t("settings.vimMode") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.vimModeDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-vim-mode" v-model="editVimModeEnabled" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-caret-browsing">{{ t("settings.caretBrowsing") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.caretBrowsingDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-caret-browsing" v-model="editCaretBrowsingEnabled" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="regex-max-match-count">{{ t("settings.regexMaxMatchCount") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.regexMaxMatchCountDescription") }}</p>
                  </div>
                  <Input
                    id="regex-max-match-count"
                    v-model.number="editRegexMaxMatchCount"
                    type="number"
                    inputmode="numeric"
                    :min="100"
                    :max="10000"
                    class="h-7 w-24 px-2 text-xs tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
                  />
                </div>
              </div>

              <Separator />

              <div class="grid gap-3 md:grid-cols-2">
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2 md:col-span-2">
                  <div class="min-w-0 space-y-1">
                    <Label for="editor-saved-sql-open-target">{{ t("settings.savedSqlOpenTarget") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ editSavedSqlOpenTargetMode === "current" ? t("settings.savedSqlOpenTargetCurrentDescription") : t("settings.savedSqlOpenTargetSavedDescription") }}
                    </p>
                  </div>
                  <Select v-model="editSavedSqlOpenTargetMode">
                    <SelectTrigger id="editor-saved-sql-open-target" class="h-8 w-44 shrink-0 px-2 text-xs">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="saved">{{ t("settings.savedSqlOpenTargetSaved") }}</SelectItem>
                      <SelectItem value="current">{{ t("settings.savedSqlOpenTargetCurrent") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-item rounded-md border bg-muted/20 p-3 md:col-span-2" data-editor-unsaved-sql-settings>
                  <div class="grid gap-4 md:grid-cols-2">
                    <div class="flex min-w-0 items-start justify-between gap-4">
                      <div class="min-w-0 space-y-1">
                        <Label for="editor-confirm-unsaved-sql-close">{{ t("settings.confirmUnsavedSqlClose") }}</Label>
                        <p class="text-xs text-muted-foreground">
                          {{ t("settings.confirmUnsavedSqlCloseDescription") }}
                        </p>
                      </div>
                      <Switch id="editor-confirm-unsaved-sql-close" v-model="editConfirmUnsavedSqlClose" class="mt-0.5" />
                    </div>

                    <div v-if="editConfirmUnsavedSqlClose" class="flex min-w-0 items-start justify-between gap-4 border-t pt-4 md:border-l md:border-t-0 md:pl-4 md:pt-0">
                      <div class="min-w-0 space-y-1">
                        <div class="flex items-center gap-2">
                          <Label for="app-close-unsaved-tabs-mode">{{ t("settings.appCloseUnsavedTabsMode") }}</Label>
                          <HelpTooltip :label="t('settings.appCloseUnsavedTabsMode')">
                            {{ t("settings.appCloseUnsavedTabsModeDescription") }}
                          </HelpTooltip>
                        </div>
                        <p class="text-xs text-muted-foreground">
                          {{ t("settings.appCloseUnsavedTabsModeHint") }}
                        </p>
                      </div>
                      <Select v-model="editAppCloseUnsavedTabsMode">
                        <SelectTrigger id="app-close-unsaved-tabs-mode" class="h-8 w-44 shrink-0">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="prompt">{{ t("settings.appCloseUnsavedTabsModePrompt") }}</SelectItem>
                          <SelectItem value="keep-drafts">{{ t("settings.appCloseUnsavedTabsModeKeepDrafts") }}</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>
                  </div>
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="generate-sql-include-database-name">{{ t("settings.generateSqlIncludeDatabaseName") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.generateSqlIncludeDatabaseNameDescription") }}
                    </p>
                  </div>
                  <Switch id="generate-sql-include-database-name" v-model="editGenerateSqlIncludeDatabaseName" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="generate-sql-quote-identifiers">{{ t("settings.generateSqlQuoteIdentifiers") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.generateSqlQuoteIdentifiersDescription") }}
                    </p>
                  </div>
                  <Switch id="generate-sql-quote-identifiers" v-model="editGenerateSqlQuoteIdentifiers" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="format-sql-on-sql-file-save">{{ t("settings.formatSqlOnSqlFileSave") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.formatSqlOnSqlFileSaveDescription") }}
                    </p>
                  </div>
                  <Switch id="format-sql-on-sql-file-save" v-model="editFormatSqlOnSqlFileSave" class="mt-0.5" />
                </div>
              </div>

              <Separator />

              <div class="space-y-3">
                <div class="flex flex-wrap items-start justify-between gap-3">
                  <div class="space-y-1">
                    <div class="text-sm font-medium text-muted-foreground">
                      {{ t("settings.sqlVariableSyntax") }}
                    </div>
                    <p v-if="editSqlVariableSyntaxDatabaseType !== 'neo4j'" class="text-xs text-muted-foreground">
                      {{ t("settings.sqlVariableSyntaxDescription") }}
                    </p>
                  </div>
                  <div class="flex flex-wrap items-center justify-end gap-3">
                    <div class="flex items-center gap-2">
                      <Label for="sql-variable-substitution-enabled" class="text-xs">
                        {{ t("settings.sqlVariableSubstitutionEnabled") }}
                      </Label>
                      <Switch id="sql-variable-substitution-enabled" v-model="editSqlVariableSubstitutionEnabled" />
                    </div>
                    <Select v-model="editSqlVariableSyntaxDatabaseType" :disabled="!editSqlVariableSubstitutionEnabled">
                      <SelectTrigger class="h-8 w-44 px-2 text-xs">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent class="max-h-72">
                        <SelectItem v-for="dbType in SQL_VARIABLE_SYNTAX_DATABASE_TYPES" :key="dbType" :value="dbType">
                          {{ dbType }}
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>
                <div class="grid gap-3 md:grid-cols-2">
                  <div v-for="key in SQL_VARIABLE_SYNTAX_KEYS" :key="key" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" :class="{ 'opacity-50': !editSqlVariableSubstitutionEnabled }">
                    <div class="min-w-0 space-y-1">
                      <Label :for="`sql-var-syntax-${key}`" class="flex items-center gap-1.5">
                        <span class="font-mono text-xs text-primary">{{ SQL_VARIABLE_SYNTAX_TOKENS[key] }}</span>
                        <span>{{ t(`settings.sqlVariableSyntax_${key}`) }}</span>
                      </Label>
                      <p class="text-xs text-muted-foreground">
                        {{ t(`settings.sqlVariableSyntax_${key}Description`) }}
                      </p>
                    </div>
                    <Switch
                      :id="`sql-var-syntax-${key}`"
                      :model-value="sqlVariableSyntaxToggle(key)"
                      :disabled="!editSqlVariableSubstitutionEnabled || (['neo4j', 'nebula'].includes(editSqlVariableSyntaxDatabaseType) && key === 'named')"
                      class="mt-0.5 shrink-0"
                      @update:model-value="(value) => setSqlVariableSyntaxToggle(key, value as boolean)"
                    />
                  </div>
                </div>
              </div>

              <Separator />

              <div data-settings-search-id="editor-sql-file" :class="['space-y-3', settingsSearchTargetClass('editor-sql-file')]">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.sqlFileSection") }}
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="external-sql-editor-max-mb">
                      {{ t("settings.externalSqlEditorMaxMb") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.externalSqlEditorMaxMbDescription", { min: MIN_EXTERNAL_SQL_EDITOR_FILE_MB, max: MAX_EXTERNAL_SQL_EDITOR_FILE_MB }) }}
                    </p>
                  </div>
                  <Input
                    id="external-sql-editor-max-mb"
                    type="number"
                    inputmode="numeric"
                    class="h-7 w-[130px] px-2 text-left text-xs tabular-nums"
                    :min="MIN_EXTERNAL_SQL_EDITOR_FILE_MB"
                    :max="MAX_EXTERNAL_SQL_EDITOR_FILE_MB"
                    :model-value="editExternalSqlEditorMaxMb"
                    @input="updateExternalSqlEditorMaxMbInput"
                  />
                </div>
              </div>
            </section>

            <section v-else-if="activeSettingsTab === 'formatter'" data-settings-search-id="formatter" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('formatter')]">
              <div class="space-y-3 rounded-md border border-border/70 bg-muted/10 p-3">
                <div class="text-sm font-medium">
                  {{ t("settings.sqlFormatterEditorShortcuts") }}
                </div>
                <div class="overflow-hidden rounded-md border border-border/70 bg-background">
                  <div
                    v-for="definition in formatterEditorShortcutDefinitions"
                    :key="definition.id"
                    class="settings-shortcut-row group -mt-px grid gap-2 border-t border-border/70 px-3 py-2 transition-colors first:mt-0 first:border-t-0 hover:bg-muted/40 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center"
                  >
                    <div class="settings-shortcut-label min-w-0">
                      <Label class="min-w-0 truncate leading-none">{{ t(definition.labelKey) }}</Label>
                    </div>
                    <div class="settings-shortcut-actions min-w-0 space-y-1 text-right">
                      <div class="settings-shortcut-controls flex items-center justify-end gap-1.5">
                        <input
                          :data-shortcut-input="definition.id"
                          :value="editingShortcutId === definition.id ? '' : formatShortcutPill(editShortcuts[definition.id])"
                          :style="{
                            width: editingShortcutId === definition.id ? shortcutPressShortcutInputWidth : `${Math.max(4, formatShortcutPill(editShortcuts[definition.id]).length + 3)}ch`,
                          }"
                          readonly
                          :aria-invalid="shortcutConflicts.includes(definition.id)"
                          :placeholder="t('settings.shortcutPressShortcut')"
                          class="h-7 w-auto min-w-12 max-w-64 shrink-0 cursor-default rounded-[6px] border border-transparent bg-background px-2.5 text-center font-mono text-[13px] font-semibold text-foreground/75 shadow-inner outline-none selection:bg-transparent placeholder:text-muted-foreground aria-invalid:border-destructive/70 aria-invalid:text-destructive aria-invalid:ring-destructive/20"
                          :class="editingShortcutId === definition.id ? 'max-w-64 cursor-text border-border/80 bg-background text-left text-foreground shadow-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/35' : ''"
                          @keydown="(event: KeyboardEvent) => onShortcutKeydown(definition.id, event)"
                          @keyup="(event: KeyboardEvent) => onShortcutKeyup(definition.id, event)"
                          @blur="modifierDoubleTapRecorder.reset"
                          @compositionstart="modifierDoubleTapRecorder.cancel"
                          :title="definition.supportsModifierDoubleTap ? t('settings.shortcutModifierDoubleTapHint') : undefined"
                        />
                        <Button
                          v-if="editingShortcutId !== definition.id"
                          type="button"
                          variant="ghost"
                          size="icon"
                          class="settings-shortcut-action-button h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                          :aria-label="t('settings.shortcutPressShortcut')"
                          @click="focusShortcutInput(definition.id)"
                        >
                          <Pencil class="h-4 w-4" />
                        </Button>
                        <Button v-else type="button" variant="ghost" size="sm" class="h-7 shrink-0 px-2 text-sm font-medium text-muted-foreground hover:text-foreground" @click="cancelShortcutEdit">
                          {{ t("settings.cancel") }}
                        </Button>
                        <Button
                          v-if="editingShortcutId !== definition.id"
                          type="button"
                          variant="ghost"
                          size="icon"
                          class="settings-shortcut-action-button h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                          :aria-label="t('settings.reset')"
                          @click="resetShortcut(definition.id)"
                        >
                          <RotateCcw class="h-4 w-4" />
                        </Button>
                        <Button
                          v-if="editingShortcutId !== definition.id && editShortcuts[definition.id]"
                          type="button"
                          variant="ghost"
                          size="icon"
                          class="settings-shortcut-action-button h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-destructive focus-visible:opacity-100 group-hover:opacity-100"
                          :aria-label="t('settings.shortcutClear')"
                          @click="clearShortcut(definition.id)"
                        >
                          <X class="h-4 w-4" />
                        </Button>
                        <span v-else-if="editingShortcutId !== definition.id" class="h-7 w-7 shrink-0" aria-hidden="true" />
                      </div>
                      <p v-if="shortcutConflicts.includes(definition.id)" class="text-xs text-destructive">
                        {{ t("settings.shortcutConflict") }}
                      </p>
                    </div>
                  </div>
                </div>
              </div>
              <SqlFormatterSettingsPanel v-model="editSqlFormatter" v-model:mode="formatterMode" @validity-change="(value: boolean) => (sqlFormatterConfigValid = value)" />
            </section>

            <section v-else-if="activeSettingsTab === 'appearance'" class="settings-appearance-section flex flex-col gap-4 py-2" data-settings-search-id="appearance" :class="settingsSearchTargetClass('appearance')">
              <div class="settings-appearance-top-grid">
                <div class="settings-appearance-field min-w-0">
                  <div class="flex h-9 items-end">
                    <Label class="whitespace-normal leading-tight">{{ t("settings.languageTitle") }}</Label>
                  </div>
                  <Select :model-value="currentLocale()" @update:model-value="onLocaleChange" @update:open="onLocaleOpenChange">
                    <SelectTrigger class="h-8 w-full gap-0.5 px-0.5" :aria-label="t('settings.languageTitle')">
                      <SelectValue>
                        <span v-if="selectedLocaleOption" class="flex min-w-0 items-center gap-0.5">
                          <LocaleFlag :option="selectedLocaleOption" />
                          <span class="truncate">{{ selectedLocaleOption.label }}</span>
                        </span>
                      </SelectValue>
                    </SelectTrigger>
                    <SelectContent class="w-[150px]" @pointerleave="restoreLocaleOptionPreview">
                      <SelectItem v-for="locale in LOCALE_OPTIONS" :key="locale.value" :value="locale.value" :text-value="locale.label" @pointerenter="scheduleLocaleOptionPreview(locale.value)" @focus="previewLocaleOption(locale.value)">
                        <div class="flex items-center gap-1">
                          <LocaleFlag :option="locale" />
                          <span>{{ locale.label }}</span>
                        </div>
                      </SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div class="settings-appearance-field min-w-0">
                  <div class="flex h-9 items-end">
                    <Label class="whitespace-normal leading-tight">{{ t("settings.colorTheme") }}</Label>
                  </div>
                  <div class="flex items-center gap-2">
                    <div class="min-w-0 flex-1">
                      <Select :model-value="themePalette" @update:model-value="onThemePaletteSelect" @update:open="onThemePaletteOpenChange">
                        <SelectTrigger class="h-8 w-full gap-1">
                          <SelectValue :placeholder="t('settings.selectColorTheme')">
                            <span v-if="selectedThemePaletteOption" class="flex min-w-0 items-center gap-1">
                              <span
                                class="h-3 w-3 shrink-0 rounded-full border border-border shadow-xs"
                                :style="{
                                  background: selectedThemePaletteOption.previewColor,
                                }"
                              />
                              <span class="truncate">{{ selectedThemePaletteOption.label }}</span>
                            </span>
                          </SelectValue>
                        </SelectTrigger>
                        <SelectContent @pointerleave="clearThemePaletteOptionPreview">
                          <SelectItem v-for="option in appThemePaletteOptions" :key="option.value" :value="option.value" @pointerenter="scheduleThemePalettePreview(option.value)" @focus="previewThemePaletteOption(option.value)">
                            <div class="flex items-center gap-2">
                              <span class="h-3 w-3 rounded-full border border-border shadow-xs" :style="{ background: option.previewColor }" />
                              {{ option.label }}
                            </div>
                          </SelectItem>
                        </SelectContent>
                      </Select>
                    </div>
                    <Button v-if="themePalette === 'custom'" type="button" variant="outline" size="sm" class="h-8 shrink-0" @click="resetCustomUiColors">
                      {{ t("settings.customUiReset") }}
                    </Button>
                  </div>
                </div>

                <div class="settings-appearance-field min-w-0">
                  <div class="flex h-9 items-end">
                    <div class="flex min-w-0 items-center gap-1">
                      <Label class="min-w-0 whitespace-normal leading-tight">{{ t("settings.uiScale") }}</Label>
                      <HelpTooltip :label="t('settings.uiScale')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                        <p>{{ t("settings.uiScaleDescription") }}</p>
                      </HelpTooltip>
                    </div>
                  </div>
                  <Select :model-value="String(editUiScale)" @update:model-value="onUiScaleChange">
                    <SelectTrigger class="h-8 w-full">
                      <SelectValue>{{ Math.round(editUiScale * 100) }}%</SelectValue>
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem v-for="scale in uiScaleOptions" :key="scale" :value="String(scale)" class="pl-2.5"> {{ Math.round(scale * 100) }}% </SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <template v-if="themePalette === 'custom'">
                  <div class="settings-appearance-field min-w-0">
                    <div class="flex h-9 items-center gap-1">
                      <Label class="truncate text-xs text-muted-foreground">{{ isDark ? t("settings.customUiEditingDark") : t("settings.customUiEditingLight") }}</Label>
                    </div>
                  </div>
                  <div v-for="def in APP_CUSTOM_UI_COLOR_DEFS" :key="def.key" class="settings-appearance-field min-w-0">
                    <div class="flex h-9 items-center justify-between gap-2">
                      <Label :for="`custom-ui-${def.key}`" class="truncate text-xs text-muted-foreground">{{ t(def.labelKey) }}</Label>
                      <input :id="`custom-ui-${def.key}`" type="color" class="h-6 w-10 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0.5" :value="activeCustomUiColors[def.key]" @input="updateCustomUiColor(def.key, ($event.target as HTMLInputElement).value)" />
                    </div>
                  </div>
                </template>
              </div>

              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="font-smoothing">{{ t("settings.fontSmoothing") }}</Label>
                  <HelpTooltip :label="t('settings.fontSmoothing')">
                    {{ t("settings.fontSmoothingDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="font-smoothing" v-model="editFontSmoothing" />
              </div>

              <div class="grid gap-3 md:grid-cols-2">
                <div class="settings-appearance-field min-w-0">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label class="min-w-0 whitespace-normal leading-tight">{{ t("settings.uiFontFamily") }}</Label>
                    <HelpTooltip :label="t('settings.uiFontFamily')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      <p>{{ t("settings.uiFontFamilyDescription") }}</p>
                    </HelpTooltip>
                  </div>
                  <SearchableSelect
                    :model-value="editUiFontFamily"
                    :options="uiFontOptions"
                    :placeholder="t('settings.selectFont')"
                    :search-placeholder="t('settings.searchFont')"
                    :empty-text="t('settings.noFontsFound')"
                    :loading-text="t('settings.loadingFonts')"
                    allow-custom
                    :display-name="displayUiFontFamily"
                    :normalize-custom="normalizeCustomFontFamilyInput"
                    :trigger-class="appearanceFontSearchTriggerClass"
                    :trigger-icon-class="appearanceFontSearchTriggerIconClass"
                    content-class="w-[var(--reka-popover-trigger-width)] min-w-[260px]"
                    :content-style="{ fontFamily: editUiFontFamily || DEFAULT_UI_FONT_FAMILY }"
                    @update:model-value="onUiFontFamilyChange"
                    @update:open="onUiFontFamilyOpenChange"
                    @option-hover="scheduleUiFontOptionPreview"
                    @option-highlight="previewUiFontOption"
                    @option-leave="restoreUiFontFamilyPreview"
                  >
                    <template #trigger-label="{ label, loading }">
                      <span class="truncate" :style="{ fontFamily: editUiFontFamily }">
                        {{ loading ? t("settings.loadingFonts") : label }}
                      </span>
                    </template>
                    <template #option-label="{ option, label }">
                      <span class="truncate" :style="fontOptionStyle(option, editUiFontFamily)">{{ label }}</span>
                    </template>
                    <template #custom-option-label="{ value }">
                      <span class="truncate" :style="{ fontFamily: value }">
                        {{
                          t("settings.useCustomFont", {
                            font: readableFontFamily(value),
                          })
                        }}
                      </span>
                    </template>
                  </SearchableSelect>
                </div>

                <div class="settings-appearance-field min-w-0">
                  <div class="flex min-w-0 items-center gap-1">
                    <Label class="min-w-0 whitespace-normal leading-tight">{{ t("settings.dataGridFontFamily") }}</Label>
                    <HelpTooltip :label="t('settings.dataGridFontFamily')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-64">
                      <p>{{ t("settings.dataGridFontFamilyDescription") }}</p>
                    </HelpTooltip>
                  </div>
                  <SearchableSelect
                    :model-value="editTableFontFamily"
                    :options="tableFontOptions"
                    :placeholder="t('settings.selectFont')"
                    :search-placeholder="t('settings.searchFont')"
                    :empty-text="t('settings.noFontsFound')"
                    :loading-text="t('settings.loadingFonts')"
                    allow-custom
                    :display-name="displayFontFamily"
                    :normalize-custom="normalizeCustomFontFamilyInput"
                    :trigger-class="appearanceFontSearchTriggerClass"
                    :trigger-icon-class="appearanceFontSearchTriggerIconClass"
                    content-class="w-[var(--reka-popover-trigger-width)] min-w-[260px]"
                    @update:model-value="onTableFontFamilyChange"
                    @update:open="(open: boolean) => open && loadSystemFontOptions()"
                  >
                    <template #trigger-label="{ label, loading }">
                      <span class="truncate" :style="{ fontFamily: editTableFontFamily }">
                        {{ loading ? t("settings.loadingFonts") : label }}
                      </span>
                    </template>
                    <template #option-label="{ option, label }">
                      <span class="truncate" :style="fontOptionStyle(option, editTableFontFamily)">{{ label }}</span>
                    </template>
                    <template #custom-option-label="{ value }">
                      <span class="truncate" :style="{ fontFamily: value }">
                        {{
                          t("settings.useCustomFont", {
                            font: readableFontFamily(value),
                          })
                        }}
                      </span>
                    </template>
                  </SearchableSelect>
                </div>
              </div>

              <div class="settings-appearance-theme-grid">
                <div class="settings-appearance-group min-w-0">
                  <Label>{{ t("settings.theme") }}</Label>
                  <div class="settings-appearance-button-row flex gap-2">
                    <Button v-for="option in appThemeModeOptions" :key="option.value" type="button" variant="outline" size="sm" class="settings-choice-button h-8 gap-1.5 px-3" :class="themeMode === option.value ? 'dbx-choice-selected' : 'text-foreground'" @click="setThemeMode(option.value)">
                      <component :is="option.icon" class="h-3.5 w-3.5" />
                      {{ option.label }}
                    </Button>
                  </div>
                </div>

                <div class="settings-appearance-group min-w-0">
                  <Label>{{ t("settings.cornerStyle") }}</Label>
                  <div class="settings-appearance-button-row flex flex-wrap gap-2">
                    <Button
                      v-for="option in appCornerStyleOptions"
                      :key="option.value"
                      type="button"
                      variant="outline"
                      size="sm"
                      class="settings-choice-button h-8 px-3"
                      :class="cornerStyle === option.value ? 'dbx-choice-selected' : 'text-foreground'"
                      :style="{ borderRadius: option.previewRadius }"
                      @click="setCornerStyle(option.value)"
                    >
                      {{ option.label }}
                    </Button>
                  </div>
                </div>
              </div>

              <Separator />

              <div class="settings-appearance-group">
                <Label>{{ t("settings.appLayout") }}</Label>
                <div class="settings-appearance-choice-grid">
                  <Button type="button" variant="outline" class="settings-choice-card h-auto justify-start border p-3" :class="editAppLayout === 'separated' ? 'dbx-choice-selected' : ''" @click="setAppLayout('separated')">
                    <TooltipProvider>
                      <Tooltip>
                        <TooltipTrigger as-child>
                          <div class="w-full min-w-0 text-left">
                            <div class="text-sm font-medium">
                              {{ t("settings.appLayoutSeparated") }}
                            </div>
                            <div :ref="(el) => setLayoutDescRef('separated', el)" class="text-xs text-muted-foreground truncate">
                              {{ t("settings.appLayoutSeparatedDescription") }}
                            </div>
                          </div>
                        </TooltipTrigger>
                        <TooltipContent v-if="layoutDescTruncated.separated.value" class="max-w-[320px] text-xs leading-relaxed">
                          {{ t("settings.appLayoutSeparatedDescription") }}
                        </TooltipContent>
                      </Tooltip>
                    </TooltipProvider>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto justify-start border p-3" :class="editAppLayout === 'classic' ? 'dbx-choice-selected' : ''" @click="setAppLayout('classic')">
                    <TooltipProvider>
                      <Tooltip>
                        <TooltipTrigger as-child>
                          <div class="w-full min-w-0 text-left">
                            <div class="text-sm font-medium">
                              {{ t("settings.appLayoutClassic") }}
                            </div>
                            <div :ref="(el) => setLayoutDescRef('classic', el)" class="text-xs text-muted-foreground truncate">
                              {{ t("settings.appLayoutClassicDescription") }}
                            </div>
                          </div>
                        </TooltipTrigger>
                        <TooltipContent v-if="layoutDescTruncated.classic.value" class="max-w-[320px] text-xs leading-relaxed">
                          {{ t("settings.appLayoutClassicDescription") }}
                        </TooltipContent>
                      </Tooltip>
                    </TooltipProvider>
                  </Button>
                </div>
              </div>

              <Separator />

              <div class="settings-appearance-group">
                <Label>{{ t("settings.tabLayout") }}</Label>
                <div class="settings-appearance-choice-grid">
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editTabLayout === 'scroll' ? 'dbx-choice-selected' : ''" @click="setTabLayout('scroll')">
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">
                        {{ t("settings.tabLayoutScroll") }}
                      </div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">
                        {{ t("settings.tabLayoutScrollDescription") }}
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editTabLayout === 'wrap' ? 'dbx-choice-selected' : ''" @click="setTabLayout('wrap')">
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">
                        {{ t("settings.tabLayoutWrap") }}
                      </div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">
                        {{ t("settings.tabLayoutWrapDescription") }}
                      </div>
                    </div>
                  </Button>
                </div>
                <div v-if="editTabLayout === 'wrap'" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <Label for="tab-wrap-max-rows">{{ t("settings.tabWrapMaxRows") }}</Label>
                  <Select :model-value="String(editTabWrapMaxRows)" @update:model-value="editTabWrapMaxRows = Number($event)">
                    <SelectTrigger id="tab-wrap-max-rows" class="w-32"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      <SelectItem v-for="rows in TAB_WRAP_ROW_LIMITS" :key="rows" :value="String(rows)">{{ rows || t("settings.tabMaxWidthUnlimited") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
              </div>

              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="min-w-0 space-y-1">
                  <Label for="cross-window-tab-drag-preview">{{ t("settings.crossWindowTabDragPreview") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.crossWindowTabDragPreviewDescription") }}</p>
                </div>
                <Switch id="cross-window-tab-drag-preview" v-model="editCrossWindowTabDragPreviewEnabled" />
              </div>

              <div class="settings-item rounded-md border bg-muted/20 px-3 py-2">
                <div :class="editColorizeConnectionTabs ? 'grid gap-4 md:grid-cols-2' : ''">
                  <div class="flex min-w-0 items-start justify-between gap-4">
                    <div class="min-w-0 space-y-1">
                      <Label for="colorize-connection-tabs">{{ t("settings.colorizeConnectionTabs") }}</Label>
                      <p class="text-xs text-muted-foreground">{{ t("settings.colorizeConnectionTabsDescription") }}</p>
                    </div>
                    <Switch id="colorize-connection-tabs" v-model="editColorizeConnectionTabs" class="mt-0.5" />
                  </div>

                  <div v-if="editColorizeConnectionTabs" class="flex min-w-0 items-start justify-between gap-4 border-t pt-4 md:border-l md:border-t-0 md:pl-4 md:pt-0">
                    <div class="min-w-0 space-y-1">
                      <Label for="colorize-connection-tabs-scope">{{ t("settings.colorizeConnectionTabsScope") }}</Label>
                      <p class="text-xs text-muted-foreground">{{ t("settings.colorizeConnectionTabsScopeDescription") }}</p>
                    </div>
                    <Select v-model="editColorizeConnectionTabsScope">
                      <SelectTrigger id="colorize-connection-tabs-scope" class="h-8 w-44 shrink-0">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="all">{{ t("settings.colorizeConnectionTabsScopeAll") }}</SelectItem>
                        <SelectItem value="active">{{ t("settings.colorizeConnectionTabsScopeActive") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>
              </div>

              <div class="settings-appearance-group">
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabPlacement") }}</Label>
                    <Select :model-value="editTabPlacement" @update:model-value="setTabPlacement($event as TabPlacement)">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="top">{{ t("settings.tabPlacementTop") }}</SelectItem>
                        <SelectItem value="bottom">{{ t("settings.tabPlacementBottom") }}</SelectItem>
                        <SelectItem value="left">{{ t("settings.tabPlacementLeft") }}</SelectItem>
                        <SelectItem value="right">{{ t("settings.tabPlacementRight") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabGroup") }}</Label>
                    <Select :model-value="editTabGroupMode" @update:model-value="setTabGroupMode($event as TabGroupMode)">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="none">{{ t("settings.tabGroupNone") }}</SelectItem>
                        <SelectItem value="database-type">{{ t("settings.tabGroupDatabaseType") }}</SelectItem>
                        <SelectItem value="database">{{ t("settings.tabGroupDatabase") }}</SelectItem>
                        <SelectItem value="connection">{{ t("settings.tabGroupConnection") }}</SelectItem>
                        <SelectItem value="sidebar">{{ t("settings.tabGroupSidebar") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabGroupRows") }}</Label>
                    <Select :model-value="editTabGroupRows" @update:model-value="setTabGroupRows($event as TabGroupRowMode)">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="single">{{ t("settings.tabGroupRowsSingle") }}</SelectItem>
                        <SelectItem value="two-row">{{ t("settings.tabGroupRowsTwoRow") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabSort") }}</Label>
                    <Select :model-value="editTabSortMode" @update:model-value="setTabSortMode($event as TabSortMode)">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="manual">{{ t("settings.tabSortManual") }}</SelectItem>
                        <SelectItem value="created-asc">{{ t("settings.tabSortCreated") }}</SelectItem>
                        <SelectItem value="title-asc">{{ t("settings.tabSortTitle") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabDoubleClickAction") }}</Label>
                    <Select v-model="editTabDoubleClickAction">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="default">{{ t("settings.tabDoubleClickActionDefault") }}</SelectItem>
                        <SelectItem value="close">{{ t("settings.tabDoubleClickActionClose") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div class="space-y-2">
                    <Label>{{ t("settings.tabMaxWidth") }}</Label>
                    <Select :model-value="String(editTabMaxWidth)" @update:model-value="setTabMaxWidth(Number($event))">
                      <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="0">{{ t("settings.tabMaxWidthUnlimited") }}</SelectItem>
                        <SelectItem value="160">{{ t("settings.tabMaxWidthCompact") }}</SelectItem>
                        <SelectItem value="200">{{ t("settings.tabMaxWidthMedium") }}</SelectItem>
                        <SelectItem value="240">{{ t("settings.tabMaxWidthStandard") }}</SelectItem>
                        <SelectItem value="320">{{ t("settings.tabMaxWidthWide") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                </div>
              </div>

              <div v-if="!isWeb && getPlatform() === 'linux'" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="linux-floating-frame">{{ t("settings.linuxFloatingFrame") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.linuxFloatingFrameDescription") }}</p>
                </div>
                <Switch id="linux-floating-frame" v-model="editLinuxFloatingFrameEnabled" />
              </div>

              <div v-if="!isWeb" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="show-tray-icon">{{ t("settings.showTrayIcon") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.showTrayIconDescription") }}
                  </p>
                </div>
                <Switch id="show-tray-icon" v-model="editShowTrayIcon" />
              </div>

              <div v-if="!isWeb" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="quit-on-close">{{ t("settings.quitOnClose") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.quitOnCloseDescription") }}
                  </p>
                </div>
                <Switch id="quit-on-close" v-model="editQuitOnClose" />
              </div>

              <Separator />

              <div data-settings-search-id="welcome-page-settings" :class="['settings-appearance-group', settingsSearchTargetClass('welcome-page-settings')]">
                <div class="flex items-center gap-1">
                  <Label>{{ t("settings.welcomePage") }}</Label>
                  <HelpTooltip :label="t('settings.welcomePage')" trigger-class="[&_svg]:h-3 [&_svg]:w-3" content-class="max-w-72">
                    <p>{{ t("settings.welcomePageDescription") }}</p>
                  </HelpTooltip>
                </div>
                <div class="settings-appearance-choice-grid">
                  <Button
                    type="button"
                    variant="outline"
                    class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3"
                    :class="editWelcomePageMode === 'intro' ? 'dbx-choice-selected' : ''"
                    :aria-pressed="editWelcomePageMode === 'intro'"
                    @click="editWelcomePageMode = 'intro'"
                  >
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">{{ t("settings.welcomePageIntro") }}</div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">{{ t("settings.welcomePageIntroDescription") }}</div>
                    </div>
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3"
                    :class="editWelcomePageMode === 'workspace' ? 'dbx-choice-selected' : ''"
                    :aria-pressed="editWelcomePageMode === 'workspace'"
                    @click="editWelcomePageMode = 'workspace'"
                  >
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">{{ t("settings.welcomePageWorkspace") }}</div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">{{ t("settings.welcomePageWorkspaceDescription") }}</div>
                    </div>
                  </Button>
                </div>
              </div>

              <div class="settings-appearance-group" data-icon-theme-settings>
                <Label>{{ t("settings.iconTheme") }}</Label>
                <div class="settings-appearance-choice-grid settings-icon-theme-grid">
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editIconTheme === 'default' ? 'dbx-choice-selected' : ''" @click="setIconTheme('default')">
                    <div class="flex w-full min-w-0 items-center gap-3 text-left">
                      <img :src="webPath('/icon-preview-default.png')" alt="DBX" class="h-12 w-12 shrink-0" />
                      <div class="min-w-0 text-left">
                        <div class="text-sm font-medium">
                          {{ t("settings.iconThemeDefault") }}
                        </div>
                        <div class="break-words whitespace-normal text-xs text-muted-foreground">
                          {{ t("settings.iconThemeDefaultDescription") }}
                        </div>
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editIconTheme === 'black' ? 'dbx-choice-selected' : ''" @click="setIconTheme('black')">
                    <div class="flex w-full min-w-0 items-center gap-3 text-left">
                      <img :src="webPath('/icon-preview-black.png')" alt="DBX" class="h-12 w-12 shrink-0" />
                      <div class="min-w-0 text-left">
                        <div class="text-sm font-medium">
                          {{ t("settings.iconThemeBlack") }}
                        </div>
                        <div class="break-words whitespace-normal text-xs text-muted-foreground">
                          {{ iconThemeBlackDescriptionText }}
                        </div>
                      </div>
                    </div>
                  </Button>
                </div>
              </div>

              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-connection-icon-style">{{ t("settings.sidebarConnectionIconStyle") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarConnectionIconStyleDescription") }}
                  </p>
                </div>
                <Select
                  :model-value="editSidebarConnectionIconStyle"
                  @update:model-value="
                    (value) => {
                      if (isSidebarConnectionIconStyle(value)) editSidebarConnectionIconStyle = value;
                    }
                  "
                >
                  <SelectTrigger id="sidebar-connection-icon-style" class="h-8 w-36 shrink-0 text-xs">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper" align="end">
                    <SelectItem v-for="style in SIDEBAR_CONNECTION_ICON_STYLES" :key="style" :value="style">
                      {{ t(`settings.sidebarConnectionIconStyle_${style}`) }}
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div v-if="!isWeb" class="settings-appearance-group" data-background-image-settings>
                <Label>{{ t("settings.backgroundImage") }}</Label>
                <p class="text-xs text-muted-foreground">{{ t("settings.backgroundImageDescription") }}</p>
                <div class="flex flex-wrap items-center gap-2">
                  <Button type="button" variant="outline" size="sm" class="h-8" @click="pickBackgroundImage">
                    {{ t("settings.backgroundImageChoose") }}
                  </Button>
                  <Button v-if="editBackgroundImage.filePath" type="button" variant="outline" size="sm" class="h-8" @click="clearBackgroundImageDraft">
                    {{ t("settings.backgroundImageClear") }}
                  </Button>
                  <span v-if="editBackgroundImage.fileName" class="min-w-0 truncate text-xs text-muted-foreground" :title="editBackgroundImage.fileName">
                    {{ editBackgroundImage.fileName }}
                  </span>
                  <span v-else class="text-xs text-muted-foreground">{{ t("settings.backgroundImageNone") }}</span>
                </div>
                <p v-if="backgroundImageFileMissing" class="text-xs text-destructive">
                  {{ t("settings.backgroundImageMissing") }}
                </p>
                <div class="space-y-1">
                  <Label for="background-image-display-mode">{{ t("settings.backgroundImageDisplayMode") }}</Label>
                  <Select :model-value="editBackgroundImage.displayMode" @update:model-value="updateBackgroundImageDisplayMode">
                    <SelectTrigger id="background-image-display-mode" class="h-8 w-48">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem v-for="mode in BACKGROUND_IMAGE_DISPLAY_MODES" :key="mode" :value="mode">
                        {{ t(`settings.backgroundImageMode${mode.charAt(0).toUpperCase()}${mode.slice(1)}`) }}
                      </SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div class="grid gap-3 sm:grid-cols-2">
                  <div class="space-y-1">
                    <div class="flex items-center justify-between gap-2">
                      <Label for="background-image-transparency" class="text-xs text-muted-foreground">{{ t("settings.backgroundImageTransparency") }}</Label>
                      <span class="text-xs text-muted-foreground">{{ backgroundImageTransparencyPercent }}%</span>
                    </div>
                    <input id="background-image-transparency" type="range" min="0" max="95" step="1" :value="backgroundImageTransparencyPercent" class="w-full accent-primary" @input="updateBackgroundImageTransparency(Number(($event.target as HTMLInputElement).value))" />
                  </div>
                  <div class="space-y-1">
                    <div class="flex items-center justify-between gap-2">
                      <Label for="background-image-blur" class="text-xs text-muted-foreground">{{ t("settings.backgroundImageBlur") }}</Label>
                      <span class="text-xs text-muted-foreground">{{ editBackgroundImage.blur }}px</span>
                    </div>
                    <input id="background-image-blur" type="range" min="0" max="20" step="1" :value="editBackgroundImage.blur" class="w-full accent-primary" @input="updateBackgroundImageBlur(Number(($event.target as HTMLInputElement).value))" />
                  </div>
                </div>
              </div>

              <Separator />

              <div class="space-y-2">
                <div class="flex items-center gap-2">
                  <Label>{{ t("settings.toolbarTitle") }}</Label>
                  <HelpTooltip :label="t('settings.toolbarTitle')" content-class="max-w-64">
                    <p>{{ t("settings.toolbarHiddenHint") }}</p>
                  </HelpTooltip>
                </div>
                <div v-if="isWeb" data-settings-search-id="appearance-web-logo-position" :class="['settings-item flex items-center justify-between gap-4 rounded-md border border-border/60 p-3', settingsSearchTargetClass('appearance-web-logo-position')]">
                  <div class="space-y-1">
                    <Label for="web-logo-position">{{ t("settings.webLogoPosition") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.webLogoPositionDescription") }}
                    </p>
                  </div>
                  <Select :model-value="editWebLogoPosition" @update:model-value="editWebLogoPosition = $event as WebLogoPosition">
                    <SelectTrigger id="web-logo-position" class="h-8 w-44 shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="left">{{ t("settings.webLogoPositionLeft") }}</SelectItem>
                      <SelectItem value="right">{{ t("settings.webLogoPositionRight") }}</SelectItem>
                      <SelectItem value="hidden">{{ t("settings.webLogoPositionHidden") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border border-border/60 p-3">
                  <div class="space-y-1">
                    <Label for="exclusive-right-sidebar-panels" class="text-sm cursor-pointer">{{ t("settings.exclusiveRightSidebarPanels") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.exclusiveRightSidebarPanelsDescription") }}
                    </p>
                  </div>
                  <Switch id="exclusive-right-sidebar-panels" v-model="editToolbarItems.exclusiveRightSidebarPanels" />
                </div>
                <p class="mt-2 text-xs text-muted-foreground">{{ t("settings.toolbarOrderHint") }}</p>
                <div class="mt-2 grid gap-3 sm:grid-cols-2">
                  <div v-for="group in TOOLBAR_SETTINGS_GROUPS" :key="group" class="min-w-0 space-y-1.5">
                    <h4 class="text-xs font-medium">{{ t(`settings.toolbarGroup_${group}`) }}</h4>
                    <ToolbarSettingsList
                      :group="group"
                      :items="toolbarGroupItems(group)"
                      :order="toolbarGroupOrder(editToolbarItemOrder, group)"
                      :visibility="editToolbarItems"
                      :pinned-menu-items="editToolbarItems.pinnedMenuItems"
                      @toggle="(key: ToolbarItemKey, visible: boolean) => (editToolbarItems[key] = visible)"
                      @toggle-pin="toggleToolbarMenuPin"
                      @reorder="(keys: ToolbarItemKey[]) => (editToolbarItemOrder = replaceToolbarItemOrder(editToolbarItemOrder, keys))"
                    />
                  </div>
                </div>
              </div>
            </section>

            <section v-else-if="activeSettingsTab === 'navigation'" data-settings-search-id="navigation" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('navigation')]">
              <SidebarActivationSettings :activation="editSidebarActivation" :column-action="editSidebarColumnDoubleClickAction" @update:activation="setSidebarActivation" @update:column-action="setSidebarColumnDoubleClickAction" />
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-browse-objects-on-database-activation">{{ t("settings.sidebarBrowseObjectsOnDatabaseActivation") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarBrowseObjectsOnDatabaseActivation')">
                    {{ t("settings.sidebarBrowseObjectsOnDatabaseActivationDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-browse-objects-on-database-activation" v-model="editSidebarBrowseObjectsOnDatabaseActivation" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-auto-expand-on-database-activation">{{ t("settings.sidebarAutoExpandOnDatabaseActivation") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarAutoExpandOnDatabaseActivation')">
                    {{ t("settings.sidebarAutoExpandOnDatabaseActivationDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-auto-expand-on-database-activation" v-model="editSidebarAutoExpandOnDatabaseActivation" :disabled="!editSidebarBrowseObjectsOnDatabaseActivation" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-table-click-navigation">{{ t("settings.sidebarTableClickNavigation") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarTableClickNavigation')">
                    {{ t("settings.sidebarTableClickNavigationDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-table-click-navigation" v-model="editSidebarTableClickNavigation" />
              </div>
              <div class="space-y-2">
                <div class="flex items-center gap-2">
                  <Label>{{ t("settings.reuseDataTab") }}</Label>
                  <HelpTooltip :label="t('settings.reuseDataTab')">
                    {{ t("settings.reuseDataTabDescription") }}
                  </HelpTooltip>
                </div>
                <div class="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 items-start justify-start overflow-hidden whitespace-normal border p-3" :class="editDataTabReuseMode === 'always-new' ? 'dbx-choice-selected' : ''" @click="editDataTabReuseMode = 'always-new'">
                    <div class="w-full min-w-0 text-left">
                      <div class="flex min-w-0 items-center gap-2">
                        <div class="min-w-0 break-words text-sm font-medium">{{ t("settings.dataTabReuseAlwaysNew") }}</div>
                        <Tooltip :open="dataTabReuseModeHelp === 'always-new'">
                          <TooltipTrigger as-child>
                            <span class="inline-flex shrink-0 cursor-help text-muted-foreground hover:text-foreground" @click.stop @pointerdown.stop @mouseenter="dataTabReuseModeHelp = 'always-new'" @mouseleave="dataTabReuseModeHelp = null">
                              <CircleHelp class="h-3.5 w-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent class="max-w-[320px] text-xs leading-relaxed" side="top" align="center" :side-offset="8">
                            {{ t("settings.dataTabReuseAlwaysNewDescription") }}
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 items-start justify-start overflow-hidden whitespace-normal border p-3" :class="editDataTabReuseMode === 'same-table' ? 'dbx-choice-selected' : ''" @click="editDataTabReuseMode = 'same-table'">
                    <div class="w-full min-w-0 text-left">
                      <div class="flex min-w-0 items-center gap-2">
                        <div class="min-w-0 break-words text-sm font-medium">{{ t("settings.dataTabReuseSameTable") }}</div>
                        <Tooltip :open="dataTabReuseModeHelp === 'same-table'">
                          <TooltipTrigger as-child>
                            <span class="inline-flex shrink-0 cursor-help text-muted-foreground hover:text-foreground" @click.stop @pointerdown.stop @mouseenter="dataTabReuseModeHelp = 'same-table'" @mouseleave="dataTabReuseModeHelp = null">
                              <CircleHelp class="h-3.5 w-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent class="max-w-[320px] text-xs leading-relaxed" side="top" align="center" :side-offset="8">
                            {{ t("settings.dataTabReuseSameTableDescription") }}
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 items-start justify-start overflow-hidden whitespace-normal border p-3" :class="editDataTabReuseMode === 'active-tab' ? 'dbx-choice-selected' : ''" @click="editDataTabReuseMode = 'active-tab'">
                    <div class="w-full min-w-0 text-left">
                      <div class="flex min-w-0 items-center gap-2">
                        <div class="min-w-0 break-words text-sm font-medium">{{ t("settings.dataTabReuseActiveTab") }}</div>
                        <Tooltip :open="dataTabReuseModeHelp === 'active-tab'">
                          <TooltipTrigger as-child>
                            <span class="inline-flex shrink-0 cursor-help text-muted-foreground hover:text-foreground" @click.stop @pointerdown.stop @mouseenter="dataTabReuseModeHelp = 'active-tab'" @mouseleave="dataTabReuseModeHelp = null">
                              <CircleHelp class="h-3.5 w-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent class="max-w-[320px] text-xs leading-relaxed" side="top" align="center" :side-offset="8">
                            {{ t("settings.dataTabReuseActiveTabDescription") }}
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>
                  </Button>
                </div>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="open-data-tabs-next-to-active">{{ t("settings.openDataTabsNextToActive") }}</Label>
                  <HelpTooltip :label="t('settings.openDataTabsNextToActive')">
                    {{ t("settings.openDataTabsNextToActiveDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="open-data-tabs-next-to-active" v-model="editOpenDataTabsNextToActive" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="open-tables-in-detached-window">{{ t("settings.openTablesInDetachedWindow") }}</Label>
                  <HelpTooltip :label="t('settings.openTablesInDetachedWindow')">
                    {{ t("settings.openTablesInDetachedWindowDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="open-tables-in-detached-window" v-model="editOpenTablesInDetachedWindow" />
              </div>
              <div class="space-y-2">
                <Label>{{ t("settings.sidebarObjectDisplay") }}</Label>
                <div class="grid grid-cols-2 gap-2">
                  <Button type="button" variant="outline" class="h-auto justify-start border p-3" :class="editSidebarObjectDisplay === 'grouped' ? 'dbx-choice-selected' : ''" @click="setSidebarObjectDisplay('grouped')">
                    <div class="text-left">
                      <div class="flex items-center gap-2">
                        <div class="text-sm font-medium">
                          {{ t("settings.sidebarObjectDisplayGrouped") }}
                        </div>
                        <Tooltip :open="sidebarObjectDisplayHelp === 'grouped'">
                          <TooltipTrigger as-child>
                            <span class="inline-flex shrink-0 cursor-help text-muted-foreground hover:text-foreground" @click.stop @pointerdown.stop @mouseenter="sidebarObjectDisplayHelp = 'grouped'" @mouseleave="sidebarObjectDisplayHelp = null">
                              <CircleHelp class="h-3.5 w-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent class="max-w-[320px] text-xs leading-relaxed" side="top" align="center" :side-offset="8">
                            {{ t("settings.sidebarObjectDisplayGroupedDescription") }}
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="h-auto justify-start border p-3" :class="editSidebarObjectDisplay === 'simple' ? 'dbx-choice-selected' : ''" @click="setSidebarObjectDisplay('simple')">
                    <div class="text-left">
                      <div class="flex items-center gap-2">
                        <div class="text-sm font-medium">
                          {{ t("settings.sidebarObjectDisplaySimple") }}
                        </div>
                        <Tooltip :open="sidebarObjectDisplayHelp === 'simple'">
                          <TooltipTrigger as-child>
                            <span class="inline-flex shrink-0 cursor-help text-muted-foreground hover:text-foreground" @click.stop @pointerdown.stop @mouseenter="sidebarObjectDisplayHelp = 'simple'" @mouseleave="sidebarObjectDisplayHelp = null">
                              <CircleHelp class="h-3.5 w-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent class="max-w-[320px] text-xs leading-relaxed" side="top" align="center" :side-offset="8">
                            {{ t("settings.sidebarObjectDisplaySimpleDescription") }}
                          </TooltipContent>
                        </Tooltip>
                      </div>
                    </div>
                  </Button>
                </div>
              </div>
              <div v-if="editSidebarObjectDisplay === 'simple'" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <Label for="sidebar-simple-hide-indexes">{{ t("settings.sidebarSimpleHideIndexes") }}</Label>
                <Switch id="sidebar-simple-hide-indexes" v-model="editSidebarSimpleHideIndexes" />
              </div>
              <div class="space-y-2">
                <div class="flex items-center gap-2">
                  <Label>{{ t("settings.routineSourceOpenMode") }}</Label>
                  <HelpTooltip :label="t('settings.routineSourceOpenMode')">
                    {{ t("settings.routineSourceOpenModeQueryTabDescription") }}
                  </HelpTooltip>
                </div>
                <div class="grid grid-cols-2 gap-2">
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editRoutineSourceOpenMode === 'query-tab' ? 'dbx-choice-selected' : ''" @click="setRoutineSourceOpenMode('query-tab')">
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">{{ t("settings.routineSourceOpenModeQueryTab") }}</div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">
                        {{ t("settings.routineSourceOpenModeQueryTabDescription") }}
                      </div>
                    </div>
                  </Button>
                  <Button type="button" variant="outline" class="settings-choice-card h-auto min-w-0 justify-start overflow-hidden whitespace-normal border p-3" :class="editRoutineSourceOpenMode === 'dialog' ? 'dbx-choice-selected' : ''" @click="setRoutineSourceOpenMode('dialog')">
                    <div class="w-full min-w-0 text-left">
                      <div class="text-sm font-medium">{{ t("settings.routineSourceOpenModeDialog") }}</div>
                      <div class="break-words whitespace-normal text-xs text-muted-foreground">
                        {{ t("settings.routineSourceOpenModeDialogDescription") }}
                      </div>
                    </div>
                  </Button>
                </div>
              </div>
              <div class="grid gap-3 md:grid-cols-2">
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-click-table-navigation-ddl">{{ t("settings.clickTableNavigationTarget") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.clickTableNavigationTargetDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-click-table-navigation-ddl" :model-value="editClickTableNavigationTarget === 'ddl'" @update:model-value="editClickTableNavigationTarget = $event ? 'ddl' : 'data'" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-object-browser-auto-open-detail">{{ t("settings.objectBrowserAutoOpenDetailPanel") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.objectBrowserAutoOpenDetailPanelDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-object-browser-auto-open-detail" v-model="editObjectBrowserAutoOpenDetailPanel" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-prefill-new-query">{{ t("settings.prefillNewQueryWithSelect") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.prefillNewQueryWithSelectDescription") }}
                    </p>
                  </div>
                  <Switch id="editor-prefill-new-query" v-model="editPrefillNewQueryWithSelect" class="mt-0.5" />
                </div>

                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="editor-open-query-on-connection">{{ t("settings.openQueryOnConnectionOpen") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.openQueryOnConnectionOpenDescription") }}</p>
                  </div>
                  <Switch id="editor-open-query-on-connection" v-model="editOpenQueryOnConnectionOpen" class="mt-0.5" />
                </div>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-table-search-enabled">{{ t("settings.sidebarTableSearchEnabled") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarTableSearchEnabled')">
                    {{ t("settings.sidebarTableSearchEnabledDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-table-search-enabled" v-model="editSidebarTableSearchEnabled" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-search-opened-databases-only">{{ t("settings.sidebarSearchOpenedDatabasesOnly") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarSearchOpenedDatabasesOnly')">
                    {{ t("settings.sidebarSearchOpenedDatabasesOnlyDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-search-opened-databases-only" v-model="editSidebarSearchOpenedDatabasesOnly" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="auto-select-active-sidebar-node">{{ t("settings.autoSelectActiveSidebarNode") }}</Label>
                  <HelpTooltip :label="t('settings.autoSelectActiveSidebarNode')">
                    {{ t("settings.autoSelectActiveSidebarNodeDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="auto-select-active-sidebar-node" v-model="editAutoSelectActiveSidebarNode" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-pin-default-database">{{ t("settings.sidebarPinDefaultDatabase") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarPinDefaultDatabase')">
                    {{ t("settings.sidebarPinDefaultDatabaseDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-pin-default-database" v-model="editSidebarPinDefaultDatabase" />
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="open-tabs-restore-mode">{{ t("settings.openTabsRestoreMode") }}</Label>
                  <HelpTooltip :label="t('settings.openTabsRestoreMode')">
                    {{ t("settings.openTabsRestoreModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editOpenTabsRestoreMode" @update:model-value="(value) => (editOpenTabsRestoreMode = value as OpenTabsRestoreMode)">
                  <SelectTrigger id="open-tabs-restore-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">{{ t("settings.openTabsRestoreModeAll") }}</SelectItem>
                    <SelectItem value="pinned">{{ t("settings.openTabsRestoreModePinned") }}</SelectItem>
                    <SelectItem value="none">{{ t("settings.openTabsRestoreModeNone") }}</SelectItem>
                  </SelectContent>
                </Select>
                <p class="text-xs text-muted-foreground">
                  {{ t("settings.openTabsRestoreModeHint") }}
                </p>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="auto-reload-restored-data-tabs">{{ t("settings.autoReloadRestoredDataTabsOnOpen") }}</Label>
                  <HelpTooltip :label="t('settings.autoReloadRestoredDataTabsOnOpen')">
                    {{ t("settings.autoReloadRestoredDataTabsOnOpenDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="auto-reload-restored-data-tabs" v-model="editAutoReloadRestoredDataTabsOnOpen" />
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="disconnect-tab-handling-mode">{{ t("settings.disconnectTabHandlingMode") }}</Label>
                  <HelpTooltip :label="t('settings.disconnectTabHandlingMode')">
                    {{ t("settings.disconnectTabHandlingModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editDisconnectTabHandlingMode" @update:model-value="onDisconnectTabHandlingModeChange">
                  <SelectTrigger id="disconnect-tab-handling-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="close-tabs">{{ t("settings.disconnectTabHandlingModeCloseTabs") }}</SelectItem>
                    <SelectItem value="keep-tabs-clear-results">
                      {{ t("settings.disconnectTabHandlingModeKeepTabsClearResults") }}
                    </SelectItem>
                    <SelectItem value="keep-tabs-keep-results">
                      {{ t("settings.disconnectTabHandlingModeKeepTabsKeepResults") }}
                    </SelectItem>
                  </SelectContent>
                </Select>
                <p class="text-xs text-muted-foreground">
                  {{ t(`settings.${disconnectTabHandlingModeDescriptionKey}`) }}
                </p>
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="delete-connection-tab-handling-mode">{{ t("settings.deleteConnectionTabHandlingMode") }}</Label>
                  <HelpTooltip :label="t('settings.deleteConnectionTabHandlingMode')">
                    {{ t("settings.deleteConnectionTabHandlingModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editDeleteConnectionTabHandlingMode" @update:model-value="onDeleteConnectionTabHandlingModeChange">
                  <SelectTrigger id="delete-connection-tab-handling-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="close-tabs">{{ t("settings.deleteConnectionTabHandlingModeCloseTabs") }}</SelectItem>
                    <SelectItem value="keep-sql-tabs">{{ t("settings.deleteConnectionTabHandlingModeKeepSqlTabs") }}</SelectItem>
                    <SelectItem value="keep-pinned-sql-tabs">
                      {{ t("settings.deleteConnectionTabHandlingModeKeepPinnedSqlTabs") }}
                    </SelectItem>
                    <SelectItem value="keep-all-tabs">{{ t("settings.deleteConnectionTabHandlingModeKeepAllTabs") }}</SelectItem>
                  </SelectContent>
                </Select>
                <p class="text-xs text-muted-foreground">
                  {{ t(`settings.${deleteConnectionTabHandlingModeDescriptionKey}`) }}
                </p>
              </div>
              <div class="settings-item flex items-center justify-between gap-3 rounded-md border bg-muted/20 px-3 py-2">
                <div class="min-w-0 space-y-1">
                  <div class="flex items-center gap-2">
                    <Label for="remember-connection-database-on-delete">{{ t("settings.rememberConnectionDatabaseOnDelete") }}</Label>
                    <HelpTooltip :label="t('settings.rememberConnectionDatabaseOnDelete')">
                      {{ t("settings.rememberConnectionDatabaseOnDeleteDescription") }}
                    </HelpTooltip>
                  </div>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.rememberConnectionDatabaseOnDeleteHint") }}
                  </p>
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="text-xs text-muted-foreground">
                      {{ t("settings.rememberedConnectionDatabaseCount", { count: rememberedConnectionDatabaseCount }) }}
                    </span>
                    <Button variant="outline" size="sm" :disabled="rememberedConnectionDatabaseCount === 0" @click="clearRememberedConnectionDatabases">
                      {{ t("settings.clearRememberedConnectionDatabases") }}
                    </Button>
                  </div>
                </div>
                <Switch id="remember-connection-database-on-delete" v-model="editRememberConnectionDatabaseOnDelete" />
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="deeplink-connection-confirm-mode">{{ t("settings.deepLinkConnectionConfirmMode") }}</Label>
                  <HelpTooltip :label="t('settings.deepLinkConnectionConfirmMode')">
                    {{ t("settings.deepLinkConnectionConfirmModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editDeepLinkConnectionConfirmMode" @update:model-value="(value) => (editDeepLinkConnectionConfirmMode = value as DeepLinkConnectionConfirmMode)">
                  <SelectTrigger id="deeplink-connection-confirm-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="always">{{ t("settings.deepLinkConnectionConfirmModeAlways") }}</SelectItem>
                    <SelectItem value="create">{{ t("settings.deepLinkConnectionConfirmModeCreate") }}</SelectItem>
                    <SelectItem value="update">{{ t("settings.deepLinkConnectionConfirmModeUpdate") }}</SelectItem>
                    <SelectItem value="all">{{ t("settings.deepLinkConnectionConfirmModeAll") }}</SelectItem>
                  </SelectContent>
                </Select>
                <p class="text-xs text-muted-foreground">
                  {{ t(`settings.${deepLinkConnectionConfirmModeDescriptionKey}`) }}
                </p>
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="duplicate-tab-title-mode">{{ t("settings.duplicateTabTitleMode") }}</Label>
                  <HelpTooltip :label="t('settings.duplicateTabTitleMode')">
                    {{ t("settings.duplicateTabTitleModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editDuplicateTabTitleMode" @update:model-value="(value) => (editDuplicateTabTitleMode = value as DuplicateTabTitleMode)">
                  <SelectTrigger id="duplicate-tab-title-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="ordinal">{{ t("settings.duplicateTabTitleModeOrdinal") }}</SelectItem>
                    <SelectItem value="connection">{{ t("settings.duplicateTabTitleModeConnection") }}</SelectItem>
                  </SelectContent>
                </Select>
                <p class="text-xs text-muted-foreground">
                  {{ t(`settings.${duplicateTabTitleModeDescriptionKey}`) }}
                </p>
              </div>
              <div class="settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-object-info-mode">{{ t("settings.sidebarObjectInfoMode") }}</Label>
                  <HelpTooltip :label="t('settings.sidebarObjectInfoMode')">
                    {{ t("settings.sidebarObjectInfoModeDescription") }}
                  </HelpTooltip>
                </div>
                <Select :model-value="editSidebarObjectInfoMode" @update:model-value="(value) => (editSidebarObjectInfoMode = value as SidebarObjectInfoMode)">
                  <SelectTrigger id="sidebar-object-info-mode" class="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="comment-inline">{{ t("settings.sidebarObjectInfoModeCommentInline") }}</SelectItem>
                    <SelectItem value="comment-aligned">{{ t("settings.sidebarObjectInfoModeCommentAligned") }}</SelectItem>
                    <SelectItem value="comment-right">{{ t("settings.sidebarObjectInfoModeCommentRight") }}</SelectItem>
                    <SelectItem value="size">{{ t("settings.sidebarObjectInfoModeSize") }}</SelectItem>
                    <SelectItem value="comment-and-size">{{ t("settings.sidebarObjectInfoModeCommentAndSize") }}</SelectItem>
                    <SelectItem value="hidden">{{ t("settings.sidebarObjectInfoModeHidden") }}</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-allow-horizontal-scroll">
                    {{ t("settings.sidebarAllowHorizontalScroll") }}
                  </Label>
                  <HelpTooltip :label="t('settings.sidebarAllowHorizontalScroll')">
                    {{ t("settings.sidebarAllowHorizontalScrollDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-allow-horizontal-scroll" v-model="editSidebarAllowHorizontalScroll" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-show-connection-endpoints">
                    {{ t("settings.sidebarShowConnectionEndpoints") }}
                  </Label>
                  <HelpTooltip :label="t('settings.sidebarShowConnectionEndpoints')">
                    {{ t("settings.sidebarShowConnectionEndpointsDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-show-connection-endpoints" v-model="editSidebarShowConnectionEndpoints" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-hover-enabled">{{ t("settings.sidebarHoverEnabled") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.sidebarHoverEnabledDescription") }}</p>
                </div>
                <Switch id="sidebar-hover-enabled" v-model="editSidebarHoverEnabled" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-hover-delay">{{ t("settings.sidebarHoverDelay") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.sidebarHoverDelayDescription") }}</p>
                </div>
                <Input
                  id="sidebar-hover-delay"
                  type="number"
                  class="w-24 text-right"
                  :disabled="!editSidebarHoverEnabled"
                  :min="SIDEBAR_HOVER_DELAY_MIN"
                  :max="SIDEBAR_HOVER_DELAY_MAX"
                  :step="50"
                  :model-value="editSidebarHoverDelay"
                  @update:model-value="
                    (value: string | number) => {
                      const n = typeof value === 'string' ? Number(value) : value;
                      if (Number.isFinite(n)) editSidebarHoverDelay = n;
                    }
                  "
                />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center gap-2">
                  <Label for="sidebar-show-tooltips">
                    {{ t("settings.sidebarShowTooltips") }}
                  </Label>
                  <HelpTooltip :label="t('settings.sidebarShowTooltips')">
                    {{ t("settings.sidebarShowTooltipsDescription") }}
                  </HelpTooltip>
                </div>
                <Switch id="sidebar-show-tooltips" v-model="editSidebarShowTooltips" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-indent">{{ t("settings.sidebarIndent") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarIndentDescription") }}
                  </p>
                </div>
                <Input
                  id="sidebar-indent"
                  type="number"
                  class="w-24 text-right"
                  :min="SIDEBAR_INDENT_MIN"
                  :max="SIDEBAR_INDENT_MAX"
                  :step="2"
                  :model-value="editSidebarIndent"
                  @update:model-value="
                    (value: string | number) => {
                      const n = typeof value === 'string' ? parseInt(value) : value;
                      if (!isNaN(n)) editSidebarIndent = n;
                    }
                  "
                />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-font-size">{{ t("settings.sidebarFontSize") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarFontSizeDescription") }}
                  </p>
                </div>
                <Input
                  id="sidebar-font-size"
                  type="number"
                  class="w-24 text-right"
                  :min="SIDEBAR_FONT_SIZE_MIN"
                  :max="SIDEBAR_FONT_SIZE_MAX"
                  :step="1"
                  :model-value="editSidebarFontSize"
                  @update:model-value="
                    (value: string | number) => {
                      const n = typeof value === 'string' ? parseInt(value) : value;
                      if (!isNaN(n)) editSidebarFontSize = n;
                    }
                  "
                />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-density">{{ t("settings.sidebarDensity") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarDensityDescription") }}
                  </p>
                </div>
                <Select
                  :model-value="editSidebarDensity"
                  @update:model-value="
                    (value) => {
                      if (isSidebarDensity(value)) editSidebarDensity = value;
                    }
                  "
                >
                  <SelectTrigger id="sidebar-density" class="h-8 w-36 text-xs">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper" align="end">
                    <SelectItem v-for="density in SIDEBAR_DENSITIES" :key="density" :value="density" class="text-xs">
                      {{ t(`settings.sidebarDensity_${density}`) }}
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div class="space-y-2">
                <Label for="sidebar-hidden-table-prefixes">{{ t("settings.sidebarHiddenTablePrefixes") }}</Label>
                <textarea
                  id="sidebar-hidden-table-prefixes"
                  v-model="editSidebarHiddenTablePrefixes"
                  class="min-h-24 w-full rounded-md border border-input bg-background px-3 py-2 text-sm outline-none transition-colors placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                  :placeholder="t('settings.sidebarHiddenTablePrefixesPlaceholder')"
                />
                <p class="text-xs text-muted-foreground">
                  {{ t("settings.sidebarHiddenTablePrefixesDescription") }}
                </p>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-copy-table-name-separator">{{ t("settings.sidebarCopyTableNameSeparator") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarCopyTableNameSeparatorDescription") }}
                  </p>
                </div>
                <Select
                  :model-value="editSidebarCopyTableNameSeparator"
                  @update:model-value="
                    (value) => {
                      if (isColumnNameCopySeparator(value)) editSidebarCopyTableNameSeparator = value;
                    }
                  "
                >
                  <SelectTrigger id="sidebar-copy-table-name-separator" class="h-8 w-44 text-xs">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper" align="end">
                    <SelectItem v-for="option in COLUMN_NAME_COPY_SEPARATOR_OPTIONS" :key="option" :value="option" class="font-mono text-xs">
                      {{ COLUMN_NAME_COPY_SEPARATOR_LABELS[option] }}
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-copy-table-name-include-schema">{{ t("settings.sidebarCopyTableNameIncludeSchema") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarCopyTableNameIncludeSchemaDescription") }}
                  </p>
                </div>
                <Switch id="sidebar-copy-table-name-include-schema" v-model="editSidebarCopyTableNameIncludeSchema" class="mt-0.5" />
              </div>
              <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                <div class="space-y-1">
                  <Label for="sidebar-table-page-size">{{ t("settings.sidebarTablePageSize") }}</Label>
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.sidebarTablePageSizeDescription") }}
                  </p>
                </div>
                <Input
                  id="sidebar-table-page-size"
                  type="number"
                  class="w-24 text-right"
                  :min="100"
                  :max="10000"
                  :step="100"
                  :model-value="editSidebarTablePageSize"
                  @update:model-value="
                    (value: string | number) => {
                      const n = typeof value === 'string' ? parseInt(value) : value;
                      if (!isNaN(n)) editSidebarTablePageSize = n;
                    }
                  "
                />
              </div>
            </section>

            <!-- Data Tab -->
            <section v-else-if="activeSettingsTab === 'data'" data-settings-search-id="data" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('data')]">
              <div data-settings-search-id="history-retention" :class="['flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('history-retention')]">
                <div class="min-w-0 space-y-1">
                  <Label for="history-retention-limit">{{ t("settings.historyRetentionLimit") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.historyRetentionDescription") }}</p>
                </div>
                <Select :model-value="String(editHistoryRetentionLimit)" :disabled="!historyRetentionLoaded || historyRetentionSaving" @update:model-value="(value) => (editHistoryRetentionLimit = Number(value))">
                  <SelectTrigger id="history-retention-limit" class="w-40 shrink-0"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem v-for="limit in HISTORY_RETENTION_LIMITS" :key="limit" :value="String(limit)">{{ limit === 0 ? t("settings.historyRetentionUnlimited") : String(limit) }}</SelectItem>
                  </SelectContent>
                </Select>
                <p v-if="historyRetentionLoading" class="text-xs text-muted-foreground">{{ t("common.loading") }}</p>
                <div v-if="historyRetentionLoadError" class="flex items-center gap-2 text-xs text-destructive" role="alert">
                  <span>{{ t("settings.historyRetentionLoadFailed", { error: historyRetentionLoadError }) }}</span>
                  <Button type="button" variant="outline" size="sm" @click="historyRetention.load">{{ t("common.retry") }}</Button>
                </div>
              </div>
              <div id="data-grid-toolbar-layout" data-settings-search-id="data-grid-toolbar-layout" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('data-grid-toolbar-layout')]">
                <div class="min-w-0 space-y-1">
                  <Label for="data-grid-toolbar-layout-select">{{ t("settings.dataGridToolbarLayout") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.dataGridToolbarLayoutDescription") }}</p>
                </div>
                <Select v-model="editDataGridToolbarLayout">
                  <SelectTrigger id="data-grid-toolbar-layout-select" class="w-48 shrink-0">
                    <SelectValue :placeholder="t('settings.dataGridToolbarLayout')" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="split">{{ t("settings.dataGridToolbarLayoutSplit") }}</SelectItem>
                    <SelectItem value="single">{{ t("settings.dataGridToolbarLayoutSingle") }}</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div data-settings-search-id="data-grid-filter-view" :class="['overflow-hidden rounded-md border bg-muted/20', settingsSearchTargetClass('data-grid-filter-view')]">
                <div class="space-y-3 p-3">
                  <div class="flex items-start justify-between gap-4">
                    <div class="min-w-0 space-y-1">
                      <Label>{{ t("settings.dataGridFilterView") }}</Label>
                      <p class="text-xs text-muted-foreground">
                        {{ t("settings.dataGridFilterViewDescription") }}
                      </p>
                    </div>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      class="h-7 shrink-0 gap-1.5 px-2 text-xs text-muted-foreground"
                      :aria-expanded="dataGridFilterViewPreviewExpanded"
                      :aria-label="t(dataGridFilterViewPreviewExpanded ? 'settings.dataGridFilterViewPreviewCollapse' : 'settings.dataGridFilterViewPreviewExpand')"
                      data-data-grid-filter-view-preview-toggle
                      @click="dataGridFilterViewPreviewExpanded = !dataGridFilterViewPreviewExpanded"
                    >
                      <Eye class="h-3.5 w-3.5" />
                      <span>{{ t("settings.dataGridFilterViewPreview") }}</span>
                      <ChevronUp v-if="dataGridFilterViewPreviewExpanded" class="h-3.5 w-3.5" />
                      <ChevronDown v-else class="h-3.5 w-3.5" />
                    </Button>
                  </div>

                  <div class="grid grid-cols-3 gap-2" data-data-grid-filter-view-options>
                    <Button
                      type="button"
                      variant="outline"
                      class="settings-choice-card h-10 min-w-0 justify-start overflow-hidden whitespace-normal border px-3"
                      :class="editDataGridFilterEditorView === 'quick' ? 'dbx-choice-selected' : ''"
                      :aria-pressed="editDataGridFilterEditorView === 'quick'"
                      @click="editDataGridFilterEditorView = 'quick'"
                    >
                      <span class="truncate">{{ t("grid.filterQuickView") }}</span>
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      class="settings-choice-card h-10 min-w-0 justify-start overflow-hidden whitespace-normal border px-3"
                      :class="editDataGridFilterEditorView === 'conditions' ? 'dbx-choice-selected' : ''"
                      :aria-pressed="editDataGridFilterEditorView === 'conditions'"
                      @click="editDataGridFilterEditorView = 'conditions'"
                    >
                      <span class="truncate">{{ t("grid.filterConditionView") }}</span>
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      class="settings-choice-card h-10 min-w-0 justify-start overflow-hidden whitespace-normal border px-3"
                      :class="editDataGridFilterEditorView === 'text' ? 'dbx-choice-selected' : ''"
                      :aria-pressed="editDataGridFilterEditorView === 'text'"
                      @click="editDataGridFilterEditorView = 'text'"
                    >
                      <span class="truncate">{{ t("grid.filterTextView") }}</span>
                    </Button>
                  </div>
                  <div v-if="editDataGridFilterEditorView !== 'quick'" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-background px-3 py-2">
                    <div class="space-y-1">
                      <Label for="data-grid-keep-filter-editor-expanded">{{ t("settings.dataGridKeepFilterEditorExpanded") }}</Label>
                      <p class="text-xs text-muted-foreground">{{ t("settings.dataGridKeepFilterEditorExpandedDescription") }}</p>
                    </div>
                    <Switch id="data-grid-keep-filter-editor-expanded" v-model="editDataGridKeepFilterEditorExpanded" />
                  </div>
                  <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-background px-3 py-2">
                    <div class="space-y-1">
                      <Label for="data-grid-order-by-visible">{{ t("settings.dataGridOrderByVisible") }}</Label>
                      <p class="text-xs text-muted-foreground">{{ t("settings.dataGridOrderByVisibleDescription") }}</p>
                    </div>
                    <Switch id="data-grid-order-by-visible" v-model="editDataGridOrderByVisible" />
                  </div>
                  <div v-if="editDataGridOrderByVisible" class="settings-item space-y-2 rounded-md border bg-background px-3 py-2">
                    <div class="flex items-center justify-between">
                      <div class="space-y-1">
                        <Label for="data-grid-where-ratio">{{ t("settings.dataGridWhereRatio") }}</Label>
                        <p class="text-xs text-muted-foreground">{{ t("settings.dataGridWhereRatioDescription") }}</p>
                      </div>
                      <span class="text-xs text-muted-foreground tabular-nums shrink-0 font-medium"> WHERE {{ Math.round(editDataGridWhereRatio * 100) }}% : ORDER BY {{ Math.round((1 - editDataGridWhereRatio) * 100) }}% </span>
                    </div>
                    <input id="data-grid-where-ratio" type="range" min="20" max="85" step="1" :value="Math.round(editDataGridWhereRatio * 100)" @input="editDataGridWhereRatio = Number(($event.target as HTMLInputElement).value) / 100" class="w-full accent-primary cursor-pointer" />
                    <div class="relative flex items-center justify-between text-xs text-muted-foreground select-none pt-0.5">
                      <div class="absolute inset-x-0 top-1/2 -translate-y-1/2 border-b border-dashed border-muted-foreground/25 pointer-events-none" />
                      <button type="button" class="relative z-10 bg-background pr-1.5 hover:text-primary hover:underline cursor-pointer transition-colors" :class="Math.round(editDataGridWhereRatio * 100) === 20 ? 'text-primary font-medium' : ''" @click="editDataGridWhereRatio = 0.2">
                        20% : 80%
                      </button>
                      <button
                        type="button"
                        class="absolute top-1/2 -translate-y-1/2 -translate-x-1/2 z-10 bg-background px-1.5 hover:text-primary hover:underline cursor-pointer transition-colors whitespace-nowrap"
                        style="left: 46.15%"
                        :class="Math.round(editDataGridWhereRatio * 100) === 50 ? 'text-primary font-medium' : ''"
                        @click="editDataGridWhereRatio = 0.5"
                      >
                        50% : 50%
                      </button>
                      <button type="button" class="relative z-10 bg-background pl-1.5 hover:text-primary hover:underline cursor-pointer transition-colors" :class="Math.round(editDataGridWhereRatio * 100) === 85 ? 'text-primary font-medium' : ''" @click="editDataGridWhereRatio = 0.85">
                        85% : 15%
                      </button>
                    </div>
                  </div>
                </div>

                <div v-if="dataGridFilterViewPreviewExpanded" class="pointer-events-none select-none overflow-hidden border-t bg-background" data-data-grid-filter-view-preview>
                  <div class="flex h-8 min-w-0 items-center border-b bg-muted/20 text-[11px]">
                    <div class="flex h-full shrink-0 items-center border-r px-2">
                      <span class="flex h-5 w-5 items-center justify-center rounded border" :class="editDataGridFilterEditorView === 'quick' ? 'border-primary/40 bg-primary/10 text-primary' : 'border-border/70 text-muted-foreground'">
                        <Filter class="h-3 w-3" />
                      </span>
                    </div>
                    <div class="flex min-w-0 items-center gap-1.5 px-2" :class="editDataGridOrderByVisible ? 'border-r' : 'flex-1'" :style="editDataGridOrderByVisible ? { flex: `0 0 ${editDataGridWhereRatio * 100}%` } : undefined">
                      <span class="shrink-0 text-muted-foreground">WHERE</span>
                      <code class="truncate text-foreground">status = 'ACTIVE'</code>
                    </div>
                    <div v-if="editDataGridOrderByVisible" class="flex min-w-0 flex-1 items-center gap-1.5 px-2">
                      <span class="shrink-0 text-muted-foreground">ORDER BY</span>
                      <code class="truncate text-foreground">id</code>
                    </div>
                  </div>

                  <div v-if="editDataGridFilterEditorView === 'quick'" class="h-[104px] bg-muted/5 p-2" data-data-grid-filter-preview-quick>
                    <div class="w-[360px] max-w-full space-y-2 rounded-md border bg-background p-2 shadow-sm">
                      <div class="flex items-center justify-between text-xs font-medium">
                        <span>{{ t("grid.filter") }}</span>
                        <Trash2 class="h-3.5 w-3.5 text-muted-foreground" />
                      </div>
                      <div class="grid grid-cols-[minmax(0,1fr)_72px_minmax(0,1fr)] gap-1.5 text-[11px]">
                        <span class="truncate rounded border px-2 py-1">status</span>
                        <span class="truncate rounded border px-2 py-1">=</span>
                        <span class="truncate rounded border px-2 py-1">ACTIVE</span>
                      </div>
                    </div>
                  </div>

                  <div v-else-if="editDataGridFilterEditorView === 'conditions'" class="flex h-[104px] flex-col bg-muted/5" data-data-grid-filter-preview-conditions>
                    <div class="flex-1 p-2">
                      <div class="grid grid-cols-[18px_minmax(0,1fr)_92px_minmax(0,1.2fr)_24px] items-center gap-1.5 text-[11px]">
                        <GripVertical class="h-3.5 w-3.5 text-muted-foreground" />
                        <span class="truncate rounded border bg-background px-2 py-1">status</span>
                        <span class="truncate rounded border bg-background px-2 py-1">=</span>
                        <span class="truncate rounded border bg-background px-2 py-1">ACTIVE</span>
                        <X class="h-3.5 w-3.5 justify-self-center text-muted-foreground" />
                      </div>
                    </div>
                    <div class="flex h-8 min-w-0 items-center gap-2 border-t bg-background/35 px-2 text-[11px]">
                      <span class="shrink-0 text-muted-foreground">{{ t("grid.filterSqlPreview") }}</span>
                      <code class="min-w-0 flex-1 truncate rounded bg-muted/35 px-1.5 py-0.5">WHERE status = 'ACTIVE'</code>
                      <span class="shrink-0 text-muted-foreground/70">{{ t("grid.applyFilter") }}</span>
                    </div>
                  </div>

                  <div v-else class="flex h-[104px] flex-col bg-muted/5" data-data-grid-filter-preview-text>
                    <div class="flex-1 px-2 py-1.5 text-[11px]">
                      <div class="grid min-h-7 grid-cols-[18px_18px_minmax(0,1fr)_72px_minmax(0,1.2fr)_36px] items-center gap-1 border-b border-border/45">
                        <GripVertical class="h-3.5 w-3.5 text-muted-foreground" />
                        <span class="flex h-3.5 w-3.5 items-center justify-center border border-primary bg-primary/10 text-primary"><Check class="h-3 w-3" /></span>
                        <span class="truncate px-1">status</span>
                        <span class="truncate px-1">=</span>
                        <span class="truncate px-1">ACTIVE</span>
                        <Plus class="h-3.5 w-3.5 justify-self-center text-muted-foreground" />
                      </div>
                    </div>
                    <div class="flex h-8 min-w-0 items-center gap-2 border-t bg-background/45 px-2 text-[11px]">
                      <span class="shrink-0 text-muted-foreground">{{ t("grid.filterSqlPreview") }}</span>
                      <code class="min-w-0 flex-1 truncate">WHERE status = 'ACTIVE'</code>
                      <span class="shrink-0 text-muted-foreground/70">{{ t("grid.applyFilter") }}</span>
                    </div>
                  </div>
                </div>
              </div>

              <Separator />

              <div class="space-y-3">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.dataGridDisplay") }}
                </div>
                <div data-settings-search-id="data-grid-type-colors" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('data-grid-type-colors')]">
                  <div class="space-y-1 min-w-0">
                    <Label>{{ t("settings.dataGridTypeColorScheme") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridTypeColorSchemeDescription") }}
                    </p>
                  </div>
                  <div class="flex items-center gap-2 shrink-0">
                    <span class="text-xs text-muted-foreground">{{ activeDataGridTypeColorSchemeName }}</span>
                    <Button variant="outline" class="h-9 w-auto px-4" @click="showDataGridTypeColorScheme = true">
                      <Palette class="mr-2 h-4 w-4" />
                      {{ t("settings.dataGridTypeColorSchemeConfigure") }}
                    </Button>
                  </div>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="table-open-page-size">
                      {{ t("settings.tableOpenPageSize") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.tableOpenPageSizeDescription") }}
                    </p>
                  </div>
                  <Input id="table-open-page-size" type="number" inputmode="numeric" class="h-7 w-24 px-2 text-left text-xs tabular-nums" :min="MIN_RESULT_PAGE_SIZE" :max="MAX_RESULT_PAGE_SIZE" :model-value="editTableOpenPageSize" @update:model-value="updateTableOpenPageSizeDraft" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="query-page-size">
                      {{ t("settings.queryPageSize") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.queryPageSizeDescription", { max: MAX_RESULT_PAGE_SIZE.toLocaleString() }) }}
                    </p>
                  </div>
                  <Input
                    id="query-page-size"
                    type="number"
                    inputmode="numeric"
                    class="h-7 w-24 px-2 text-left text-xs tabular-nums"
                    :min="MIN_RESULT_PAGE_SIZE"
                    :max="MAX_RESULT_PAGE_SIZE"
                    :model-value="editPageSize"
                    :aria-invalid="queryResultRowLimitViolated"
                    @update:model-value="updatePageSizeDraft"
                  />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="tableOpenSortMode">{{ t("settings.tableOpenSortMode") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.tableOpenSortDescription") }}</p>
                  </div>
                  <Select v-model="editTableOpenSortMode">
                    <SelectTrigger id="tableOpenSortMode" class="h-8 w-44 shrink-0 text-xs">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="none">{{ t("settings.tableSortUnchanged") }}</SelectItem>
                      <SelectItem value="database">{{ t("settings.tableSortDatabase") }}</SelectItem>
                      <SelectItem value="local">{{ t("settings.tableSortLocal") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="tableDatabaseSortDirection">{{ t("settings.tableDatabaseSortDirection") }}</Label>
                  </div>
                  <Select v-model="editTableDatabaseSortDirection">
                    <SelectTrigger id="tableDatabaseSortDirection" class="h-8 w-36 shrink-0 text-xs">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="asc">{{ t("settings.tableSortAscending") }}</SelectItem>
                      <SelectItem value="desc">{{ t("settings.tableSortDescending") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="tableLocalSortDirection">{{ t("settings.tableLocalSortDirection") }}</Label>
                  </div>
                  <Select v-model="editTableLocalSortDirection">
                    <SelectTrigger id="tableLocalSortDirection" class="h-8 w-36 shrink-0 text-xs">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="asc">{{ t("settings.tableSortAscending") }}</SelectItem>
                      <SelectItem value="desc">{{ t("settings.tableSortDescending") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div data-settings-search-id="default-auto-keep-results" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('default-auto-keep-results')]">
                  <div class="min-w-0 space-y-1">
                    <Label for="default-auto-keep-results">{{ t("settings.defaultAutoKeepResults") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.defaultAutoKeepResultsDescription") }}</p>
                  </div>
                  <Switch id="default-auto-keep-results" v-model="editDefaultAutoKeepResults" :aria-label="t('settings.defaultAutoKeepResults')" />
                </div>
                <div data-settings-search-id="pin-result-tab-on-click" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('pin-result-tab-on-click')]">
                  <div class="min-w-0 space-y-1">
                    <Label for="pin-result-tab-on-click">{{ t("settings.pinResultTabOnClick") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.pinResultTabOnClickDescription") }}</p>
                  </div>
                  <Switch id="pin-result-tab-on-click" v-model="editPinResultTabOnClick" :aria-label="t('settings.pinResultTabOnClick')" />
                </div>
                <div data-settings-search-id="multi-statement-default-view" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('multi-statement-default-view')]">
                  <div class="min-w-0 space-y-1">
                    <Label for="multi-statement-default-view">{{ t("settings.multiStatementDefaultView") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.multiStatementDefaultViewDescription") }}</p>
                  </div>
                  <Select v-model="editMultiStatementDefaultView">
                    <SelectTrigger id="multi-statement-default-view" class="h-8 w-32 shrink-0">
                      <SelectValue :placeholder="t('settings.multiStatementDefaultView')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="result">{{ t("tabs.tableData") }}</SelectItem>
                      <SelectItem value="summary">{{ t("tabs.executionSummary") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div data-settings-search-id="default-explain-view" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('default-explain-view')]">
                  <div class="min-w-0 space-y-1">
                    <Label for="default-explain-view">{{ t("settings.defaultExplainView") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.defaultExplainViewDescription") }}</p>
                  </div>
                  <Select v-model="editDefaultExplainView">
                    <SelectTrigger id="default-explain-view" class="h-8 w-36 shrink-0">
                      <SelectValue :placeholder="t('settings.defaultExplainView')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="canvas">{{ t("explain.canvas") }}</SelectItem>
                      <SelectItem value="tree">{{ t("explain.tree") }}</SelectItem>
                      <SelectItem value="summary">{{ t("explain.summary") }}</SelectItem>
                      <SelectItem value="table">{{ t("explain.standardTable") }}</SelectItem>
                      <SelectItem value="raw">{{ t("explain.raw") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div data-settings-search-id="query-result-max-rows" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="query-result-max-rows-enabled">
                      {{ t("settings.queryResultMaxRows") }}
                    </Label>
                    <p class="text-xs" :class="queryResultRowLimitViolated ? 'text-destructive' : 'text-muted-foreground'">
                      {{ queryResultRowLimitViolated ? t("settings.queryResultMaxRowsTooSmall", { pageSize: editPageSize }) : editQueryResultMaxRowsEnabled ? t("settings.queryResultMaxRowsDescription") : t("settings.queryResultMaxRowsUnlimitedDescription") }}
                    </p>
                  </div>
                  <div class="flex shrink-0 items-center gap-2">
                    <Input
                      id="query-result-max-rows"
                      type="number"
                      inputmode="numeric"
                      class="h-7 w-[130px] px-2 text-left text-xs tabular-nums"
                      :min="1"
                      :max="MAX_QUERY_RESULT_MAX_ROWS"
                      :model-value="editQueryResultMaxRows"
                      :disabled="!editQueryResultMaxRowsEnabled"
                      :aria-invalid="queryResultRowLimitViolated"
                      @input="updateQueryResultMaxRowsInput"
                    />
                    <Switch id="query-result-max-rows-enabled" v-model="editQueryResultMaxRowsEnabled" :aria-label="t('settings.queryResultMaxRowsEnabled')" />
                  </div>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="infinite-scroll">
                      {{ t("settings.infiniteScroll") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.infiniteScrollDescription") }}
                    </p>
                  </div>
                  <Switch id="infinite-scroll" v-model="editInfiniteScroll" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="auto-calculate-total-rows">
                      {{ t("settings.autoCalculateTotalRows") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.autoCalculateTotalRowsDescription") }}
                    </p>
                  </div>
                  <Switch id="auto-calculate-total-rows" v-model="editAutoCalculateTotalRows" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="show-column-comments-in-header">
                      {{ t("settings.showColumnCommentsInHeader") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showColumnCommentsInHeaderDescription") }}
                    </p>
                  </div>
                  <Switch id="show-column-comments-in-header" v-model="editShowColumnCommentsInHeader" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="min-w-0 space-y-1">
                    <Label for="column-comments-in-info-area">{{ t("settings.dataGridColumnCommentsInInfoArea") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.dataGridColumnCommentsInInfoAreaDescription") }}</p>
                  </div>
                  <Switch id="column-comments-in-info-area" v-model="editDataGridColumnCommentsInInfoArea" class="shrink-0" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="show-column-types-in-header">
                      {{ t("settings.showColumnTypesInHeader") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showColumnTypesInHeaderDescription") }}
                    </p>
                  </div>
                  <Switch id="show-column-types-in-header" v-model="editShowColumnTypesInHeader" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="show-column-header-tooltips">
                      {{ t("settings.showColumnHeaderTooltips") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showColumnHeaderTooltipsDescription") }}
                    </p>
                  </div>
                  <Switch id="show-column-header-tooltips" v-model="editShowColumnHeaderTooltips" />
                </div>
                <div class="settings-item space-y-3 rounded-md border bg-muted/20 p-3">
                  <div class="flex items-center justify-between gap-4">
                    <div class="min-w-0 space-y-1">
                      <Label>{{ t("settings.resultTabNamingMode") }}</Label>
                      <p class="text-xs text-muted-foreground">
                        {{ t("settings.resultTabNamingModeDescription") }}
                      </p>
                    </div>
                    <Select v-model="editResultTabNamingMode">
                      <SelectTrigger class="h-8 w-48 shrink-0">
                        <SelectValue :placeholder="t('settings.resultTabNamingMode')" />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="source">{{ t("settings.resultTabNamingModeSource") }}</SelectItem>
                        <SelectItem value="ordinal">{{ t("settings.resultTabNamingModeOrdinal") }}</SelectItem>
                        <SelectItem value="comment">{{ t("settings.resultTabNamingModeComment") }}</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div v-if="editResultTabNamingMode === 'source'" class="flex items-center justify-between gap-4 border-t border-border/60 pt-3">
                    <div class="space-y-1 pl-1">
                      <Label for="result-tab-prefer-comments">{{ t("settings.resultTabPreferComments") }}</Label>
                      <p class="text-xs text-muted-foreground">{{ t("settings.resultTabPreferCommentsDescription") }}</p>
                    </div>
                    <Switch id="result-tab-prefer-comments" v-model="editResultTabPreferComments" />
                  </div>
                  <div v-if="editResultTabNamingMode === 'source'" class="flex items-center justify-between gap-4 border-t border-border/60 pt-3">
                    <div class="space-y-1 pl-1">
                      <Label for="show-result-source-database">
                        {{ t("settings.showResultSourceDatabase") }}
                      </Label>
                      <p class="text-xs text-muted-foreground">
                        {{ t("settings.showResultSourceDatabaseDescription") }}
                      </p>
                    </div>
                    <Switch id="show-result-source-database" v-model="editShowResultSourceDatabase" />
                  </div>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-show-transpose-field-metadata">
                      {{ t("settings.dataGridShowTransposeFieldMetadata") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridShowTransposeFieldMetadataDescription") }}
                    </p>
                  </div>
                  <Switch id="data-grid-show-transpose-field-metadata" v-model="editDataGridShowTransposeFieldMetadata" :disabled="editDataGridTransposeMetadataInInfoColumn" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="min-w-0 space-y-1">
                    <Label for="data-grid-transpose-metadata-in-info-column">{{ t("settings.dataGridTransposeMetadataInInfoColumn") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.dataGridTransposeMetadataInInfoColumnDescription") }}</p>
                  </div>
                  <Switch id="data-grid-transpose-metadata-in-info-column" v-model="editDataGridTransposeMetadataInInfoColumn" class="shrink-0" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="colorize-data-grid-cell-types">
                      {{ t("settings.colorizeDataGridCellTypes") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.colorizeDataGridCellTypesDescription") }}
                    </p>
                  </div>
                  <Switch id="colorize-data-grid-cell-types" v-model="editColorizeDataGridCellTypes" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="show-index-indicators-in-header">
                      {{ t("settings.showIndexIndicatorsInHeader") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.showIndexIndicatorsInHeaderDescription") }}
                    </p>
                  </div>
                  <Switch id="show-index-indicators-in-header" v-model="editShowIndexIndicatorsInHeader" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="compact-column-header-actions">
                      {{ t("settings.compactColumnHeaderActions") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.compactColumnHeaderActionsDescription") }}
                    </p>
                  </div>
                  <Switch id="compact-column-header-actions" v-model="editCompactColumnHeaderActions" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-quick-entry">
                      {{ t("settings.dataGridQuickEntry") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridQuickEntryDescription") }}
                    </p>
                  </div>
                  <Switch id="data-grid-quick-entry" v-model="editDataGridQuickEntry" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-auto-transpose-single-row">
                      {{ t("settings.dataGridAutoTransposeSingleRow") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridAutoTransposeSingleRowDescription") }}
                    </p>
                  </div>
                  <Switch id="data-grid-auto-transpose-single-row" v-model="editDataGridAutoTransposeSingleRow" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-cell-detail-button-visible">
                      {{ t("settings.dataGridCellDetailButtonVisible") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridCellDetailButtonVisibleDescription") }}
                    </p>
                  </div>
                  <Switch id="data-grid-cell-detail-button-visible" v-model="editDataGridCellDetailButtonVisible" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-cell-detail-dialog-default">
                      {{ t("settings.dataGridCellDetailDialogDefault") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridCellDetailDialogDefaultDescription") }}
                    </p>
                  </div>
                  <Switch id="data-grid-cell-detail-dialog-default" v-model="editDataGridCellDetailDialogDefault" />
                </div>
                <div data-settings-search-id="data-grid-crosshair" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-crosshair-highlight">
                      {{ t("settings.dataGridCrosshairHighlight") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridCrosshairHighlightDescription") }}
                    </p>
                  </div>
                  <div class="flex items-center gap-3">
                    <div v-if="editDataGridCrosshairHighlight" class="flex flex-wrap items-center gap-2.5">
                      <div class="flex items-center gap-1.5">
                        <Label for="data-grid-crosshair-row-bg" class="text-xs text-muted-foreground">{{ t("settings.dataGridCrosshairRowBg") }}</Label>
                        <input
                          id="data-grid-crosshair-row-bg"
                          type="color"
                          class="h-6 w-8 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0.5"
                          :value="editDataGridCrosshairRowBg || (isDark ? '#4b5462' : '#aec3e0')"
                          @input="editDataGridCrosshairRowBg = ($event.target as HTMLInputElement).value"
                        />
                        <Button v-if="editDataGridCrosshairRowBg" type="button" variant="ghost" size="sm" class="h-6 px-1 text-[11px] text-muted-foreground hover:text-foreground" @click="editDataGridCrosshairRowBg = ''">
                          {{ t("settings.reset") }}
                        </Button>
                      </div>
                      <div class="flex items-center gap-1.5">
                        <Label for="data-grid-crosshair-col-bg" class="text-xs text-muted-foreground">{{ t("settings.dataGridCrosshairColBg") }}</Label>
                        <input
                          id="data-grid-crosshair-col-bg"
                          type="color"
                          class="h-6 w-8 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0.5"
                          :value="editDataGridCrosshairColBg || (isDark ? '#626f82' : '#8eaad2')"
                          @input="editDataGridCrosshairColBg = ($event.target as HTMLInputElement).value"
                        />
                        <Button v-if="editDataGridCrosshairColBg" type="button" variant="ghost" size="sm" class="h-6 px-1 text-[11px] text-muted-foreground hover:text-foreground" @click="editDataGridCrosshairColBg = ''">
                          {{ t("settings.reset") }}
                        </Button>
                      </div>
                    </div>
                    <Switch id="data-grid-crosshair-highlight" v-model="editDataGridCrosshairHighlight" />
                  </div>
                </div>
                <div data-settings-search-id="data-grid-striped-rows" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-striped-rows">
                      {{ t("settings.dataGridStripedRows") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.dataGridStripedRowsDescription") }}
                    </p>
                  </div>
                  <div class="flex items-center gap-3">
                    <div v-if="editDataGridStripedRows" class="flex items-center gap-1.5">
                      <Label for="data-grid-zebra-row-bg" class="text-xs text-muted-foreground">{{ t("settings.dataGridZebraRowBg") }}</Label>
                      <input
                        id="data-grid-zebra-row-bg"
                        type="color"
                        class="h-6 w-8 shrink-0 cursor-pointer rounded border border-border bg-transparent p-0.5"
                        :value="editDataGridZebraRowBg || (isDark ? '#28282b' : '#f0f0f0')"
                        @input="editDataGridZebraRowBg = ($event.target as HTMLInputElement).value"
                      />
                      <Button v-if="editDataGridZebraRowBg" type="button" variant="ghost" size="sm" class="h-6 px-1 text-[11px] text-muted-foreground hover:text-foreground" @click="editDataGridZebraRowBg = ''">
                        {{ t("settings.reset") }}
                      </Button>
                    </div>
                    <Switch id="data-grid-striped-rows" v-model="editDataGridStripedRows" />
                  </div>
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="data-grid-show-whitespace">{{ t("settings.dataGridShowWhitespace") }}</Label>
                    <p class="text-xs text-muted-foreground">{{ t("settings.dataGridShowWhitespaceDescription") }}</p>
                  </div>
                  <Switch id="data-grid-show-whitespace" v-model="editDataGridShowWhitespace" />
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="space-y-1">
                    <Label for="flattening-multi-line">
                      {{ t("settings.flatteningMultiLineText") }}
                    </Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.flatteningMultiLineTextDescription") }}
                    </p>
                  </div>
                  <Switch id="flattening-multi-line" v-model="editFlatteningMultiLineText" />
                </div>
              </div>

              <template v-if="!isWeb">
                <div class="space-y-3">
                  <div class="text-sm font-medium text-muted-foreground">DuckDB</div>
                  <div class="settings-item space-y-3 rounded-md border bg-muted/20 px-3 py-2">
                    <div class="flex items-start justify-between gap-4">
                      <div class="space-y-1">
                        <Label for="duckdb-worker-process-isolation">
                          {{ t("settings.duckDbWorkerProcessIsolation") }}
                        </Label>
                        <p class="text-xs text-muted-foreground">
                          {{ t("settings.duckDbWorkerProcessIsolationDescription") }}
                        </p>
                      </div>
                      <Switch id="duckdb-worker-process-isolation" v-model="editDuckDbWorkerProcessIsolation" class="mt-0.5" />
                    </div>
                    <div class="flex items-start justify-between gap-4">
                      <div class="space-y-1">
                        <Label for="duckdb-worker-max-processes">
                          {{ t("settings.duckDbWorkerMaxProcesses") }}
                        </Label>
                        <p class="text-xs text-muted-foreground">
                          {{ t("settings.duckDbWorkerMaxProcessesDescription") }}
                        </p>
                      </div>
                      <Input
                        id="duckdb-worker-max-processes"
                        v-model.number="editDuckDbWorkerMaxProcesses"
                        type="number"
                        class="h-8 w-20 text-right [&::-webkit-inner-spin-button]:appearance-none"
                        :min="DUCKDB_WORKER_MAX_PROCESSES_MIN"
                        :max="DUCKDB_WORKER_MAX_PROCESSES_MAX"
                        :step="1"
                        @blur="editDuckDbWorkerMaxProcesses = normalizeDuckDbWorkerMaxProcesses(editDuckDbWorkerMaxProcesses)"
                      />
                    </div>
                    <div v-if="duckDbWorkerSettingsRequireRestart" class="flex flex-wrap items-center gap-2 border-t pt-2">
                      <p class="text-xs font-medium text-amber-600 dark:text-amber-400">
                        {{ t("settings.duckDbWorkerProcessIsolationRestartRequired") }}
                      </p>
                      <Button type="button" variant="outline" size="sm" class="h-7 gap-1.5 px-2 text-xs" :disabled="duckDbRestarting || hasApplyBlocker" @click="restartDbxForDuckDbIsolation">
                        <Loader2 v-if="duckDbRestarting" class="size-3.5 animate-spin" />
                        <RefreshCw v-else class="size-3.5" />
                        {{ t("settings.restartDbx") }}
                      </Button>
                    </div>
                  </div>
                </div>

                <Separator />
              </template>

              <div data-settings-search-id="global-number-grouping" class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2" :class="settingsSearchTargetClass('global-number-grouping')">
                <div class="min-w-0 space-y-1">
                  <Label for="global-number-grouping">{{ t("settings.globalNumberGrouping") }}</Label>
                  <p class="text-xs text-muted-foreground">{{ t("settings.globalNumberGroupingDescription") }}</p>
                </div>
                <Switch id="global-number-grouping" v-model="editGlobalNumberGrouping" />
              </div>

              <div class="space-y-3">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.dateTimeSection") }}
                </div>
                <div class="settings-item grid gap-3 rounded-md border bg-muted/20 px-3 py-3 sm:grid-cols-[minmax(0,1fr)_minmax(220px,0.8fr)] sm:items-center">
                  <div>
                    <Label>{{ t("settings.globalDateTimeDisplayFormat") }}</Label>
                    <p class="mt-1 text-xs text-muted-foreground">
                      {{ t("settings.globalDateTimeDisplayFormatDescription") }}
                    </p>
                  </div>
                  <SearchableSelect
                    v-model="editGlobalDateTimeDisplayFormat"
                    :options="globalDateTimeFormatOptions"
                    :display-name="globalDateTimeRawFormatLabel"
                    :placeholder="t('settings.dateTimeFormatRaw')"
                    :search-placeholder="t('settings.dateTimeFormatSearchPlaceholder')"
                    :empty-text="t('settings.dateTimeFormatEmpty')"
                    :normalize-custom="normalizeSupportedDateTimePattern"
                    allow-custom
                    clearable
                    trigger-variant="outline"
                    trigger-class="h-9 w-full max-w-none justify-between"
                  />
                  <div>
                    <Label>{{ t("settings.globalDateTimeExportFormat") }}</Label>
                    <p class="mt-1 text-xs text-muted-foreground">
                      {{ t("settings.globalDateTimeExportFormatDescription") }}
                    </p>
                  </div>
                  <SearchableSelect
                    v-model="editGlobalDateTimeExportFormat"
                    :options="globalDateTimeFormatOptions"
                    :display-name="globalDateTimeRawFormatLabel"
                    :placeholder="t('settings.dateTimeFormatRaw')"
                    :search-placeholder="t('settings.dateTimeFormatSearchPlaceholder')"
                    :empty-text="t('settings.dateTimeFormatEmpty')"
                    :normalize-custom="normalizeSupportedDateTimePattern"
                    allow-custom
                    clearable
                    trigger-variant="outline"
                    trigger-class="h-9 w-full max-w-none justify-between"
                  />
                  <div>
                    <Label>{{ t("settings.globalDateTimeImportFormat") }}</Label>
                    <p class="mt-1 text-xs text-muted-foreground">
                      {{ t("settings.globalDateTimeImportFormatDescription") }}
                    </p>
                  </div>
                  <SearchableSelect
                    v-model="editGlobalDateTimeImportFormat"
                    :options="globalDateTimeFormatOptions"
                    :display-name="globalDateTimeAutoFormatLabel"
                    :placeholder="t('settings.dateTimeFormatAuto')"
                    :search-placeholder="t('settings.dateTimeFormatSearchPlaceholder')"
                    :empty-text="t('settings.dateTimeFormatEmpty')"
                    :normalize-custom="normalizeSupportedDateTimePattern"
                    allow-custom
                    clearable
                    trigger-variant="outline"
                    trigger-class="h-9 w-full max-w-none justify-between"
                  />
                </div>
              </div>

              <Separator />

              <div id="redis-key-templates" data-settings-search-id="redis-key-templates" class="space-y-3">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.redisKeyTemplatesSection") }}
                </div>
                <div class="space-y-2">
                  <Label for="redis-key-templates-input">{{ t("settings.redisKeyTemplates") }}</Label>
                  <textarea
                    id="redis-key-templates-input"
                    v-model="editRedisKeyTemplates"
                    class="dbx-editor-font-family min-h-24 w-full rounded-md border border-input bg-background px-3 py-2 text-xs outline-none transition-colors placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                    :placeholder="t('settings.redisKeyTemplatesPlaceholder')"
                    spellcheck="false"
                  />
                  <p class="text-xs text-muted-foreground">
                    {{ t("settings.redisKeyTemplatesDescription") }}
                  </p>
                </div>
                <div class="space-y-2">
                  <Label for="redis-database-display-limit-input">{{ t("settings.redisDatabaseDisplayLimit") }}</Label>
                  <div class="flex items-center gap-3">
                    <Input
                      id="redis-database-display-limit-input"
                      type="number"
                      list="redis-database-display-limits"
                      :min="REDIS_DATABASE_DISPLAY_LIMIT_MIN"
                      :max="REDIS_DATABASE_DISPLAY_LIMIT_MAX"
                      step="10"
                      v-model.number="editRedisDatabaseDisplayLimit"
                      class="settings-export-number-input h-9 w-28 [&::-webkit-inner-spin-button]:appearance-none"
                    />
                    <datalist id="redis-database-display-limits">
                      <option v-for="size in REDIS_DATABASE_DISPLAY_LIMIT_OPTIONS" :key="size" :value="size" />
                    </datalist>
                    <span class="text-xs text-muted-foreground">{{ t("settings.redisDatabaseDisplayLimitDescription") }}</span>
                  </div>
                </div>
              </div>

              <Separator />

              <div class="space-y-3">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.exportSection") }}
                </div>
                <div class="flex items-center justify-between gap-4">
                  <Label for="csv-without-bom">{{ t("settings.csvWithoutBom") }}</Label>
                  <Switch id="csv-without-bom" v-model="editCsvWithoutBom" />
                </div>
                <div class="flex items-start justify-between gap-4">
                  <div class="min-w-0 space-y-0.5">
                    <Label for="csv-quote-mode">{{ t("settings.csvQuoteMode") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.csvQuoteModeDescription") }}
                    </p>
                  </div>
                  <Select v-model="editCsvQuoteMode">
                    <SelectTrigger id="csv-quote-mode" class="h-8 w-44 shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">{{ t("settings.csvQuoteModeAll") }}</SelectItem>
                      <SelectItem value="necessary">{{ t("settings.csvQuoteModeNecessary") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div class="flex items-start justify-between gap-4">
                  <div class="min-w-0 space-y-0.5">
                    <Label for="csv-null-mode">{{ t("settings.csvNullMode") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.csvNullModeDescription") }}
                    </p>
                  </div>
                  <Select v-model="editCsvNullMode">
                    <SelectTrigger id="csv-null-mode" class="h-8 w-44 shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="marker">{{ t("settings.csvNullModeMarker") }}</SelectItem>
                      <SelectItem value="empty">{{ t("settings.csvNullModeEmpty") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div data-settings-search-id="data-export-file-name-source" :class="['flex items-start justify-between gap-4', settingsSearchTargetClass('data-export-file-name-source')]">
                  <div class="min-w-0 space-y-0.5">
                    <Label for="query-result-export-file-name-source">{{ t("settings.queryResultExportFileNameSource") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.queryResultExportFileNameSourceDescription") }}
                    </p>
                  </div>
                  <Select v-model="editQueryResultExportFileNameSource">
                    <SelectTrigger id="query-result-export-file-name-source" class="h-8 w-56 shrink-0">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="result-label">{{ t("settings.queryResultExportFileNameSourceResultLabel") }}</SelectItem>
                      <SelectItem value="tab-title">{{ t("settings.queryResultExportFileNameSourceTabTitle") }}</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
                <div data-settings-search-id="data-export-preferred-path" :class="['space-y-2', settingsSearchTargetClass('data-export-preferred-path')]">
                  <Label for="export-preferred-path">{{ t("settings.preferredExportPath") }}</Label>
                  <div class="flex items-center gap-2">
                    <Input id="export-preferred-path" v-model="editPreferredExportPath" :placeholder="t('settings.preferredExportPathPlaceholder')" class="h-9 flex-1 font-mono text-xs" />
                    <Button v-if="!isWeb" type="button" variant="outline" size="sm" class="h-9 shrink-0 px-2.5" :title="t('settings.preferredExportPathChoose')" :aria-label="t('settings.preferredExportPathChoose')" @click="pickPreferredExportPath">
                      <FolderOpen class="h-4 w-4" />
                    </Button>
                    <Button v-if="editPreferredExportPath" type="button" variant="ghost" size="sm" class="h-9 shrink-0 px-2" :title="t('settings.preferredExportPathClear')" :aria-label="t('settings.preferredExportPathClear')" @click="editPreferredExportPath = ''">
                      <X class="h-4 w-4" />
                    </Button>
                  </div>
                  <p class="text-xs text-muted-foreground">{{ t("settings.preferredExportPathDescription") }}</p>
                </div>
                <div v-if="!isWeb" data-settings-search-id="data-dameng-client-bin-dir" :class="['space-y-2', settingsSearchTargetClass('data-dameng-client-bin-dir')]">
                  <Label for="dameng-client-bin-dir">{{ t("settings.damengClientBinDir") }}</Label>
                  <div class="flex items-center gap-2">
                    <Input id="dameng-client-bin-dir" v-model="editDamengClientBinDir" :placeholder="t('settings.damengClientBinDirPlaceholder')" class="h-9 flex-1 font-mono text-xs" />
                    <Button v-if="!isWeb" type="button" variant="outline" size="sm" class="h-9 shrink-0 px-2.5" :title="t('settings.damengClientBinDirChoose')" :aria-label="t('settings.damengClientBinDirChoose')" @click="pickDamengClientBinDir">
                      <FolderOpen class="h-4 w-4" />
                    </Button>
                    <Button v-if="editDamengClientBinDir" type="button" variant="ghost" size="sm" class="h-9 shrink-0 px-2" :title="t('settings.damengClientBinDirClear')" :aria-label="t('settings.damengClientBinDirClear')" @click="editDamengClientBinDir = ''">
                      <X class="h-4 w-4" />
                    </Button>
                  </div>
                  <p class="text-xs text-muted-foreground">{{ t("settings.damengClientBinDirDescription") }}</p>
                </div>
                <div v-if="!isWeb" data-settings-search-id="data-export-auto-open-folder" :class="['flex items-start justify-between gap-3', settingsSearchTargetClass('data-export-auto-open-folder')]">
                  <div class="space-y-0.5">
                    <Label for="export-auto-open-folder">{{ t("settings.autoOpenExportFolder") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.autoOpenExportFolderDescription") }}
                    </p>
                  </div>
                  <Switch id="export-auto-open-folder" v-model="editAutoOpenExportFolder" class="mt-0.5" />
                </div>
                <div data-settings-search-id="data-export-apply-column-formatters" :class="['flex items-start justify-between gap-3', settingsSearchTargetClass('data-export-apply-column-formatters')]">
                  <div class="space-y-0.5">
                    <Label for="export-apply-column-formatters">{{ t("settings.applyColumnFormattersOnExport") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.applyColumnFormattersOnExportDescription") }}
                    </p>
                  </div>
                  <Switch id="export-apply-column-formatters" v-model="editApplyColumnFormattersOnExport" class="mt-0.5" />
                </div>
                <div class="space-y-2">
                  <Label>{{ t("settings.exportBatchSize") }}</Label>
                  <div class="flex items-center gap-3">
                    <Input type="number" list="export-batch-sizes" min="100" max="100000" step="100" v-model.number="editExportBatchSize" class="settings-export-number-input h-9 w-28 [&::-webkit-inner-spin-button]:appearance-none" />
                    <datalist id="export-batch-sizes">
                      <option value="500" />
                      <option value="1000" />
                      <option value="2000" />
                      <option value="5000" />
                      <option value="10000" />
                    </datalist>
                    <span class="text-xs text-muted-foreground">{{ t("settings.exportBatchSizeDescription") }}</span>
                  </div>
                </div>
                <div class="flex items-start justify-between gap-3">
                  <div class="space-y-0.5">
                    <Label for="export-row-limit-enabled">{{ t("settings.exportRowLimitEnabled") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.exportRowLimitEnabledDescription") }}
                    </p>
                  </div>
                  <Switch id="export-row-limit-enabled" v-model="editExportRowLimitEnabled" class="mt-0.5" />
                </div>
                <div class="space-y-2">
                  <Label for="export-row-limit">{{ t("settings.exportRowLimit") }}</Label>
                  <div class="flex items-center gap-3">
                    <Input id="export-row-limit" type="number" min="100" max="2147483647" step="100" v-model.number="editExportRowLimit" :disabled="!editExportRowLimitEnabled" class="settings-export-number-input h-9 w-32 [&::-webkit-inner-spin-button]:appearance-none" />
                    <span class="text-xs text-muted-foreground">
                      {{ editExportRowLimitEnabled ? t("settings.exportRowLimitDescription") : t("settings.exportRowLimitUnlimited") }}
                    </span>
                  </div>
                </div>
                <div class="flex items-start justify-between gap-3">
                  <div class="space-y-0.5">
                    <Label for="query-export-keyset-enabled">{{ t("settings.queryExportKeysetOptimizationEnabled") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.queryExportKeysetOptimizationEnabledDescription") }}
                    </p>
                  </div>
                  <Switch id="query-export-keyset-enabled" v-model="editQueryExportKeysetOptimizationEnabled" class="mt-0.5" />
                </div>
              </div>

              <Separator />

              <div v-if="isWeb" data-settings-search-id="data-sql-file-upload" :class="['space-y-3', settingsSearchTargetClass('data-sql-file-upload')]">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.sqlFileSection") }}
                </div>
              </div>

              <Separator />

              <div data-settings-search-id="data-performance" :class="['space-y-3', settingsSearchTargetClass('data-performance')]">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.performanceSection") }}
                </div>
                <div class="settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2">
                  <div class="min-w-0 space-y-1">
                    <Label for="metadata-cache-memory-limit">{{ t("settings.metadataCacheMemoryLimit") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.metadataCacheMemoryLimitDescription") }}
                    </p>
                  </div>
                  <div class="flex shrink-0 items-center gap-2">
                    <Input id="metadata-cache-memory-limit" v-model.number="editMetadataCacheMaxMemoryMb" type="number" :min="METADATA_CACHE_MIN_MEMORY_MB" :max="METADATA_CACHE_HARD_MAX_MEMORY_MB" :step="16" class="h-8 w-24 text-right" />
                    <span class="text-xs text-muted-foreground">MB</span>
                  </div>
                </div>
              </div>

              <Separator />

              <div class="space-y-3">
                <div class="text-sm font-medium text-muted-foreground">
                  {{ t("settings.tableStructureSection") }}
                </div>
                <div ref="tableColumnTemplateSectionRef" data-settings-search-id="table-column-templates" :class="['settings-item space-y-2 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('table-column-templates')]">
                  <div class="flex items-start justify-between gap-3">
                    <div class="space-y-1">
                      <Label>{{ t("settings.tableColumnTemplateFields") }}</Label>
                      <p class="text-xs text-muted-foreground">
                        {{ t("settings.tableColumnTemplateFieldsDescription") }}
                      </p>
                    </div>
                    <div class="flex items-center gap-2">
                      <Select v-model="editTableColumnTemplateDatabaseType">
                        <SelectTrigger class="h-8 w-44 px-2 text-xs">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent class="max-h-72">
                          <SelectItem v-for="dbType in TABLE_COLUMN_TEMPLATE_DATABASE_TYPES" :key="dbType" :value="dbType">
                            {{ dbType }}
                          </SelectItem>
                        </SelectContent>
                      </Select>
                      <Button type="button" size="sm" variant="outline" @click="addTableColumnTemplateRow">
                        {{ t("settings.tableColumnTemplateAdd") }}
                      </Button>
                    </div>
                  </div>
                  <div class="overflow-x-auto rounded-md border bg-background">
                    <table class="w-full min-w-[900px] border-separate border-spacing-0 text-xs">
                      <thead class="bg-muted/50 text-muted-foreground">
                        <tr>
                          <th class="w-8 border-b px-2 py-1.5" />
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateColumn") }}
                          </th>
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateType") }}
                          </th>
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateLength") }}
                          </th>
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateDefault") }}
                          </th>
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateRequired") }}
                          </th>
                          <th class="border-b px-2 py-1.5 text-left font-medium">
                            {{ t("settings.tableColumnTemplateComment") }}
                          </th>
                          <th class="w-10 border-b px-2 py-1.5" />
                        </tr>
                      </thead>
                      <tbody>
                        <tr v-for="row in visibleTableColumnTemplateRows" :key="row.id" :data-table-column-template-row-id="row.id" :class="draggedTableColumnTemplateRowId === row.id ? 'opacity-60' : ''">
                          <td class="border-b px-2 py-1.5 align-middle">
                            <button
                              type="button"
                              class="flex h-7 w-6 cursor-grab touch-none items-center justify-center rounded text-muted-foreground hover:bg-muted hover:text-foreground active:cursor-grabbing"
                              :aria-label="t('settings.tableColumnTemplateDragHandle')"
                              @pointerdown="startTableColumnTemplateRowDrag(row.id, $event)"
                            >
                              <GripVertical class="h-3.5 w-3.5" />
                            </button>
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <Input v-model="row.name" class="h-7 px-2 text-xs" />
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <SearchableSelect
                              :model-value="tableColumnTemplateBaseTypeForSelectedDatabase(row)"
                              :options="tableColumnTemplateTypeOptions(editTableColumnTemplateDatabaseType)"
                              :placeholder="t('settings.tableColumnTemplateNoPresetType')"
                              :search-placeholder="t('structureEditor.typePlaceholder')"
                              :empty-text="t('structureEditor.noMatchingType')"
                              :loading-text="t('common.loading')"
                              :allow-custom="true"
                              :trigger-class="['h-7 w-full px-2 font-mono text-xs']"
                              @update:model-value="setTableColumnTemplateBaseTypeForSelectedDatabase(row, $event)"
                            />
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <Input :model-value="tableColumnTemplateLengthForSelectedDatabase(row)" class="h-7 w-28 px-2 font-mono text-xs" :disabled="isTableColumnTemplateLengthDisabled(row)" @update:model-value="setTableColumnTemplateLengthForSelectedDatabase(row, String($event))" />
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <Input v-model="row.defaultValue" class="h-7 px-2 font-mono text-xs" />
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <Switch v-model="row.required" />
                          </td>
                          <td class="border-b px-2 py-1.5">
                            <Input v-model="row.comment" class="h-7 px-2 text-xs" />
                          </td>
                          <td class="border-b px-2 py-1.5 text-right">
                            <Button type="button" variant="ghost" size="icon" class="h-7 w-7" @click="removeTableColumnTemplateRow(row.id)">
                              <X class="h-3.5 w-3.5" />
                            </Button>
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </div>
              </div>
            </section>

            <section v-else-if="activeSettingsTab === 'shortcuts'" data-settings-search-id="shortcuts" :class="['flex flex-col gap-2 py-2', settingsSearchTargetClass('shortcuts')]">
              <div class="flex items-center gap-2">
                <div class="relative min-w-0 flex-1">
                  <Search class="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted-foreground" />
                  <Input v-model="shortcutSearchQuery" autocomplete="off" :placeholder="t('settings.shortcutSearchPlaceholder')" class="h-9 pl-9 text-sm" />
                </div>
                <!-- #11787：VS Code 式键盘录入。data-shortcut-recorder 只在录入态渲染：
                     App.vue 的两个 capture 阶段全局快捷键处理器按「焦点元素是否带该属性」
                     决定让路，非录入态焦点停在这个按钮上的行为与普通按钮一致。 -->
                <LightTooltip :text="shortcutRecording ? t('settings.shortcutRecordKeysRecordingHint') : t('settings.shortcutRecordKeys')" :open-on-focus="false">
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    class="h-9 w-9 shrink-0"
                    :class="shortcutRecording ? 'bg-primary/10 text-primary ring-2 ring-primary/40' : ''"
                    :aria-pressed="shortcutRecording"
                    :aria-label="t('settings.shortcutRecordKeys')"
                    :data-shortcut-recorder="shortcutRecording ? 'active' : undefined"
                    @click="toggleShortcutRecording"
                    @keydown="onShortcutRecorderKeydown"
                    @blur="onShortcutRecorderBlur"
                  >
                    <Keyboard class="h-4 w-4" />
                  </Button>
                </LightTooltip>
                <!-- 冲突摘要只需计数，明细进浮层：不再用整条横幅占掉列表高度。
                     计数随搜索同口径（见 visibleShortcutConflict* computeds）；
                     页脚的应用门禁保持全局，不受搜索影响。 -->
                <LightTooltip v-if="visibleShortcutConflictIds.length > 0" :text="t('settings.shortcutConflictSummaryTooltip', { count: visibleShortcutConflictIds.length, pairs: visibleShortcutConflictPairCount })">
                  <span class="inline-flex h-9 shrink-0 cursor-help items-center gap-1.5 rounded-md border border-destructive/25 bg-destructive/10 px-2 text-[11.5px] font-medium tabular-nums text-destructive">
                    <span class="size-1.5 rounded-full bg-current" aria-hidden="true" />
                    {{ t("settings.shortcutConflictBadge", { count: visibleShortcutConflictIds.length }) }}
                  </span>
                </LightTooltip>
                <LightTooltip v-if="visibleCrossScopeShortcutConflictIds.length > 0" :text="t('settings.shortcutCrossScopeSummaryTooltip', { count: visibleCrossScopeShortcutConflictIds.length, pairs: visibleCrossScopeShortcutPairCount })">
                  <span class="inline-flex h-9 shrink-0 cursor-help items-center gap-1.5 rounded-md border border-warning/30 bg-warning/10 px-2 text-[11.5px] font-medium tabular-nums text-warning">
                    <span class="size-1.5 rounded-full bg-current" aria-hidden="true" />
                    <!-- 黄色徽章按“组”（pairs）计数，避免与行级绑定条目数混淆。 -->
                    {{ t("settings.shortcutCrossScopeBadge", { count: visibleCrossScopeShortcutPairCount }) }}
                  </span>
                </LightTooltip>
              </div>

              <!-- 录入态的操作提示常驻一条：此时焦点在录入按钮上，tooltip 不可用，
                   Esc/Backspace 这两个控制键必须让用户看得见；窗口不在前台时提示要换
                   成「按键会被别的应用先抢走」，否则静默待命看起来就是功能失灵。 -->
              <p v-if="shortcutRecording" class="rounded-md border px-3 py-1.5 text-xs" :class="shortcutRecordingWindowActive ? 'border-primary/30 bg-primary/5 text-muted-foreground' : 'border-warning/40 bg-warning/10 text-warning'" aria-live="polite">
                {{ shortcutRecordingWindowActive ? t("settings.shortcutRecordKeysRecordingHint") : t("settings.shortcutRecordKeysWindowInactive") }}
              </p>

              <div v-if="filteredShortcutDefinitions.length === 0" class="rounded-md border border-border/70 px-3 py-8 text-center text-sm text-muted-foreground">
                {{ t("settings.shortcutSearchNoResults") }}
              </div>

              <!-- 二级归类：按作用域分组，组头吸顶。顺序即运行时优先级（越外层越先响应）。
                   分组容器刻意不用 overflow-hidden —— 它会成为嵌套滚动容器，使组头吸顶失效；
                   圆角改由组头（上）与末行（下）分别承担。 -->
              <div v-else class="flex flex-col gap-2">
                <section v-for="group in shortcutScopeGroups" :key="group.scope" class="rounded-md border border-border/70 bg-background">
                  <header
                    class="sticky top-0 z-10 flex cursor-pointer items-center gap-2 rounded-t-md border-b border-border/70 bg-popover px-3 py-2 outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    role="button"
                    tabindex="0"
                    :aria-expanded="isShortcutScopeExpanded(group)"
                    :aria-controls="shortcutScopeContentId(group.scope)"
                    :aria-label="`${group.label} · ${isShortcutScopeExpanded(group) ? t('settings.shortcutGroupCollapse') : t('settings.shortcutGroupExpand')}`"
                    @click="toggleShortcutScope(group.scope)"
                    @keydown.enter.prevent="toggleShortcutScope(group.scope)"
                    @keydown.space.prevent="toggleShortcutScope(group.scope)"
                  >
                    <component :is="shortcutScopeIcon(group.scope)" class="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                    <h3 class="shrink-0 text-[13px] leading-none font-semibold">{{ group.label }}</h3>
                    <span class="shrink-0 rounded-sm border border-border/80 px-1 font-mono text-[10px] leading-4 text-muted-foreground/75">{{ group.scope }}</span>
                    <span class="shrink-0 text-[11px] tabular-nums text-muted-foreground">{{ t("settings.shortcutGroupCount", { count: group.definitions.length }) }}</span>
                    <LightTooltip v-if="group.unboundCount > 0" :text="t('settings.shortcutGroupUnboundTooltip')">
                      <span class="shrink-0 cursor-help text-[11px] tabular-nums text-muted-foreground/70">
                        {{ t("settings.shortcutGroupUnbound", { count: group.unboundCount }) }}
                      </span>
                    </LightTooltip>
                    <LightTooltip v-if="group.conflictCount > 0" :text="t('settings.shortcutConflictSummaryTooltip', { count: group.conflictCount, pairs: group.conflictPairCount })">
                      <span class="inline-flex shrink-0 cursor-help items-center gap-1 text-[11px] font-medium tabular-nums text-destructive"> <span class="size-[5px] rounded-full bg-current" aria-hidden="true" />{{ group.conflictCount }} </span>
                    </LightTooltip>
                    <LightTooltip v-if="group.crossScopeCount > 0" :text="t('settings.shortcutCrossScopeSummaryTooltip', { count: group.crossScopeCount, pairs: group.crossScopePairCount })">
                      <span class="inline-flex shrink-0 cursor-help items-center gap-1 text-[11px] font-medium tabular-nums text-warning"> <span class="size-[5px] rounded-full bg-current" aria-hidden="true" />{{ group.crossScopeCount }} </span>
                    </LightTooltip>
                    <span class="ml-auto hidden truncate text-[11px] text-muted-foreground xl:block">{{ group.hint }}</span>
                    <ChevronDown class="settings-shortcut-chevron h-3.5 w-3.5 shrink-0 text-muted-foreground" :class="{ 'settings-shortcut-chevron--expanded': isShortcutScopeExpanded(group) }" aria-hidden="true" />
                  </header>
                  <div :id="shortcutScopeContentId(group.scope)" class="settings-shortcut-drawer" :class="{ 'settings-shortcut-drawer--expanded': isShortcutScopeExpanded(group) }" :aria-hidden="!isShortcutScopeExpanded(group)" :inert="!isShortcutScopeExpanded(group)">
                    <div class="settings-shortcut-drawer-inner">
                      <div
                        v-for="(definition, index) in group.definitions"
                        :key="definition.id"
                        class="settings-shortcut-row group grid gap-2 border-t border-border/70 px-3 py-2 transition-colors hover:bg-muted/40 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center"
                        :class="index === group.definitions.length - 1 ? 'rounded-b-md' : ''"
                        :style="{ '--shortcut-row-index': index }"
                        :data-conflict="shortcutConflictMap[definition.id] ? 'true' : undefined"
                        :data-cross-scope="shortcutHasCrossScopeConflict(definition) ? 'true' : undefined"
                      >
                        <div class="settings-shortcut-label min-w-0">
                          <div class="flex min-w-0 items-center gap-2">
                            <Label class="min-w-0 truncate leading-none">{{ t(definition.labelKey) }}</Label>
                            <!-- scope 已由分组标题承载，行内不再重复散章 -->
                            <LightTooltip v-if="isShortcutModified(definition)" :text="t('settings.shortcutModifiedTagTooltip')">
                              <span class="shrink-0 cursor-help rounded-sm border border-border/90 px-1 text-[10px] leading-4 text-muted-foreground">
                                {{ t("settings.shortcutModifiedTag") }}
                              </span>
                            </LightTooltip>
                          </div>
                        </div>
                        <div class="settings-shortcut-actions min-w-0 text-right">
                          <div class="settings-shortcut-controls flex items-center justify-end gap-1.5">
                            <!-- 冲突解释改为悬停才出现：默认只留胶囊颜色这一条定位线索。 -->
                            <LightTooltip side="left" :disabled="editingShortcutId === definition.id" :text="shortcutConflictHintText(definition)" content-class="max-w-[320px]">
                              <input
                                :data-shortcut-input="definition.id"
                                :value="editingShortcutId === definition.id ? '' : formatShortcutPill(editShortcuts[definition.id])"
                                :style="{
                                  width: editingShortcutId === definition.id ? shortcutPressShortcutInputWidth : `${Math.max(4, formatShortcutPill(editShortcuts[definition.id]).length + 3)}ch`,
                                }"
                                readonly
                                :aria-invalid="shortcutConflicts.includes(definition.id)"
                                :placeholder="t('settings.shortcutPressShortcut')"
                                class="settings-shortcut-pill h-7 w-auto min-w-12 max-w-64 shrink-0 cursor-default rounded-[6px] border border-transparent bg-muted px-2.5 text-center font-mono text-[13px] font-semibold text-foreground/75 shadow-inner outline-none selection:bg-transparent placeholder:text-muted-foreground aria-invalid:border-destructive/55 aria-invalid:text-destructive"
                                :class="editingShortcutId === definition.id ? 'max-w-64 cursor-text border-border/80 bg-background text-left text-foreground shadow-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/35' : ''"
                                @keydown="(event: KeyboardEvent) => onShortcutKeydown(definition.id, event)"
                                @keyup="(event: KeyboardEvent) => onShortcutKeyup(definition.id, event)"
                                @blur="modifierDoubleTapRecorder.reset"
                                @compositionstart="modifierDoubleTapRecorder.cancel"
                                :title="definition.supportsModifierDoubleTap ? t('settings.shortcutModifierDoubleTapHint') : undefined"
                              />
                            </LightTooltip>
                            <Button
                              v-if="editingShortcutId !== definition.id"
                              type="button"
                              variant="ghost"
                              size="icon"
                              class="settings-shortcut-action-button settings-shortcut-action-button--fix h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                              :aria-label="t('settings.shortcutPressShortcut')"
                              @click="focusShortcutInput(definition.id)"
                            >
                              <Pencil class="h-4 w-4" />
                            </Button>
                            <Button v-else type="button" variant="ghost" size="sm" class="h-7 shrink-0 px-2 text-sm font-medium text-muted-foreground hover:text-foreground" @click="cancelShortcutEdit">
                              {{ t("settings.cancel") }}
                            </Button>
                            <Button
                              v-if="editingShortcutId !== definition.id"
                              type="button"
                              variant="ghost"
                              size="icon"
                              class="settings-shortcut-action-button settings-shortcut-action-button--fix h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                              :aria-label="t('settings.reset')"
                              @click="resetShortcut(definition.id)"
                            >
                              <RotateCcw class="h-4 w-4" />
                            </Button>
                            <Button
                              v-if="editingShortcutId !== definition.id && editShortcuts[definition.id]"
                              type="button"
                              variant="ghost"
                              size="icon"
                              class="settings-shortcut-action-button h-7 w-7 shrink-0 text-muted-foreground opacity-0 transition-opacity hover:text-destructive focus-visible:opacity-100 group-hover:opacity-100"
                              :aria-label="t('settings.shortcutClear')"
                              @click="clearShortcut(definition.id)"
                            >
                              <X class="h-4 w-4" />
                            </Button>
                            <span v-else-if="editingShortcutId !== definition.id" class="h-7 w-7 shrink-0" aria-hidden="true" />
                          </div>
                        </div>
                      </div>
                    </div>
                  </div>
                </section>
              </div>

              <div class="mt-6 border-t border-border/70 pt-6" data-settings-search-id="sql-shortcuts">
                <div class="mb-4 flex items-center justify-between gap-3">
                  <div class="min-w-0">
                    <h3 class="text-sm font-medium">{{ t("settings.sqlShortcutsTitle") }}</h3>
                    <p class="mt-1 text-sm text-muted-foreground">
                      {{ t("settings.sqlShortcutsDescription") }}
                    </p>
                  </div>
                  <Button variant="outline" size="sm" class="shrink-0" @click="openAddSqlShortcutDialog">
                    <Plus class="mr-2 h-4 w-4" />
                    {{ t("settings.sqlShortcutsAdd") }}
                  </Button>
                </div>

                <div v-if="editSqlShortcuts.length === 0" class="rounded-md border border-dashed border-border/70 px-3 py-8 text-center text-sm text-muted-foreground">
                  {{ t("settings.sqlShortcutsEmpty") }}
                </div>
                <div v-else class="overflow-x-auto rounded-md border">
                  <table class="w-full min-w-[900px] text-sm">
                    <thead>
                      <tr class="border-b bg-muted/50">
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.sqlShortcutsLabel") }}</th>
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.sqlShortcutsSource") }}</th>
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.shortcutPressShortcut") }}</th>
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.sqlShortcutsDatabaseTypes") }}</th>
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.snippetsStatus") }}</th>
                        <th class="px-3 py-2 text-left font-medium whitespace-nowrap">{{ t("settings.sqlShortcutsSql") }}</th>
                        <th class="px-3 py-2 w-20"></th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="action in editSqlShortcuts" :key="action.id" class="border-b last:border-b-0 hover:bg-muted/30" :class="action.enabled === false ? 'text-muted-foreground' : ''">
                        <td class="px-3 py-2">{{ sqlShortcutDisplayLabel(action) }}</td>
                        <td class="px-3 py-2">
                          <Badge variant="outline" class="h-5 rounded-md px-1.5 text-[11px]" :class="isBuiltinSqlShortcut(action.id) ? 'border-primary/40 text-primary' : 'text-muted-foreground'">
                            {{ isBuiltinSqlShortcut(action.id) ? t("settings.sqlShortcutsSourceBuiltin") : t("settings.sqlShortcutsSourceCustom") }}
                          </Badge>
                        </td>
                        <td class="px-3 py-2">
                          <Badge variant="outline" class="h-5 rounded-md px-1.5 font-mono text-[11px] text-muted-foreground">
                            {{ action.shortcut ? formatShortcutPill(action.shortcut) : t("settings.sqlShortcutsUnbound") }}
                          </Badge>
                        </td>
                        <td class="max-w-[180px] truncate px-3 py-2 text-xs text-muted-foreground" :title="sqlShortcutDatabaseTypesLabel(action)">
                          {{ sqlShortcutDatabaseTypesLabel(action) }}
                        </td>
                        <td class="px-3 py-2">
                          <div class="flex items-center gap-2">
                            <Switch :id="`sql-shortcut-enabled-${action.id}`" :model-value="action.enabled !== false" size="sm" :aria-label="t('settings.sqlShortcutsToggle')" @update:model-value="(value: boolean) => setSqlShortcutEnabled(action.id, value)" />
                            <Label :for="`sql-shortcut-enabled-${action.id}`" class="text-xs font-normal text-muted-foreground">
                              {{ action.enabled === false ? t("settings.snippetsDisabled") : t("settings.snippetsEnabled") }}
                            </Label>
                          </div>
                        </td>
                        <td class="max-w-[300px] truncate px-3 py-2 font-mono text-xs text-muted-foreground" :title="sqlShortcutListSql(action)">{{ sqlShortcutListSql(action) }}</td>
                        <td class="px-3 py-2">
                          <div class="flex items-center gap-1">
                            <Button variant="ghost" size="icon-xs" @click="openEditSqlShortcutDialog(action)">
                              <Pencil class="size-3.5" />
                            </Button>
                            <Button v-if="!isBuiltinSqlShortcut(action.id)" variant="ghost" size="icon-xs" @click="confirmDeleteSqlShortcut(action)">
                              <Trash2 class="size-3.5" />
                            </Button>
                          </div>
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <p v-if="hasSqlShortcutConflicts" class="mt-2 text-xs text-destructive">
                  {{ t("settings.shortcutConflict") }}
                </p>
              </div>
            </section>

            <!-- Snippets Tab -->
            <section v-else-if="activeSettingsTab === 'snippets'" data-settings-search-id="snippets" :class="['flex flex-col gap-4 py-2', settingsSearchTargetClass('snippets')]">
              <div class="flex items-center justify-between">
                <p class="text-sm text-muted-foreground">
                  {{ t("settings.snippetsDescription") }}
                </p>
                <div class="flex shrink-0 items-center gap-2">
                  <Button v-if="selectedSnippetCount > 0" variant="outline" size="sm" @click="deleteSelectedSnippets">
                    <Trash2 class="mr-2 h-4 w-4" />
                    {{ t("settings.snippetsDeleteSelected", { count: selectedSnippetCount }) }}
                  </Button>
                  <Button variant="outline" size="sm" :disabled="snippetsImporting" @click="onImportSnippetsClick">
                    <Loader2 v-if="snippetsImporting" class="mr-2 h-4 w-4 animate-spin" />
                    <Upload v-else class="mr-2 h-4 w-4" />
                    {{ t("settings.snippetsImport") }}
                  </Button>
                  <Button variant="outline" size="sm" :disabled="snippetsExporting || editSnippets.length === 0" @click="onExportSnippetsClick">
                    <Loader2 v-if="snippetsExporting" class="mr-2 h-4 w-4 animate-spin" />
                    <Download v-else class="mr-2 h-4 w-4" />
                    {{ t("settings.snippetsExport") }}
                  </Button>
                  <Button variant="outline" size="sm" @click="openAddSnippetDialog">
                    <Plus class="mr-2 h-4 w-4" />
                    {{ t("settings.snippetsAdd") }}
                  </Button>
                </div>
              </div>

              <div data-settings-search-id="snippet-trigger-key" :class="['settings-item flex items-center justify-between gap-4 rounded-md border bg-muted/20 px-3 py-2', settingsSearchTargetClass('snippet-trigger-key')]">
                <div class="min-w-0 space-y-1">
                  <Label>{{ t("settings.snippetTriggerKey") }}</Label>
                  <p class="text-xs leading-tight text-muted-foreground">
                    {{ t("settings.snippetTriggerKeyDescription") }}
                  </p>
                </div>
                <Select :model-value="editSnippetTriggerKey" @update:model-value="onSnippetTriggerKeyChange">
                  <SelectTrigger class="h-8 w-44 shrink-0">
                    <SelectValue :placeholder="t('settings.snippetTriggerKey')" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="tab">{{ t("settings.snippetTriggerKeyTab") }}</SelectItem>
                    <SelectItem value="space">{{ t("settings.snippetTriggerKeySpace") }}</SelectItem>
                    <SelectItem value="both">{{ t("settings.snippetTriggerKeyBoth") }}</SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div class="rounded-md border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
                <p>{{ t("settings.snippetsPlaceholderHint") }}</p>
                <pre class="mt-2 overflow-x-auto whitespace-pre-wrap rounded bg-background/70 px-2 py-1.5 font-mono text-[11px] leading-relaxed text-foreground">
SELECT t.*
FROM ${1:table} t
WHERE t.del_flag = 0
LIMIT 100;</pre>
              </div>

              <div class="flex items-center gap-2">
                <div class="relative w-full max-w-sm">
                  <Search class="pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground" />
                  <Input v-model="snippetFilter" :placeholder="t('settings.snippetsFilterPlaceholder')" class="pl-8" autocomplete="off" spellcheck="false" />
                </div>
                <p v-if="snippetFilter.trim()" class="whitespace-nowrap text-xs text-muted-foreground">
                  {{ t("settings.snippetsFilterCount", { shown: visibleSnippets.length, total: editSnippets.length }) }}
                </p>
                <Button v-if="snippetFilter" variant="ghost" size="sm" class="h-7 shrink-0 px-2" :aria-label="t('settings.snippetsFilterClear')" @click="snippetFilter = ''">
                  <X class="h-3.5 w-3.5" />
                </Button>
              </div>

              <div class="overflow-x-auto rounded-md border">
                <table class="w-full min-w-[760px] text-sm">
                  <thead>
                    <tr class="border-b bg-muted/50">
                      <th class="px-3 py-2 w-10">
                        <input type="checkbox" class="h-3.5 w-3.5 accent-primary" :checked="allSnippetsSelected" :aria-label="t('settings.snippetsSelectAll')" @change="toggleAllSnippetsSelected(($event.target as HTMLInputElement).checked)" />
                      </th>
                      <th class="px-3 py-2 text-left font-medium whitespace-nowrap">
                        {{ t("settings.snippetsLabel") }}
                      </th>
                      <th class="px-3 py-2 text-left font-medium whitespace-nowrap">
                        {{ t("settings.snippetsPrefix") }}
                      </th>
                      <th class="px-3 py-2 text-left font-medium whitespace-nowrap">
                        {{ t("settings.snippetsStatus") }}
                      </th>
                      <th class="px-3 py-2 text-left font-medium whitespace-nowrap">
                        {{ t("settings.snippetsBody") }}
                      </th>
                      <th class="px-3 py-2 w-20"></th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-if="visibleSnippets.length === 0" class="hover:bg-muted/30">
                      <td colspan="6" class="px-3 py-8 text-center text-sm text-muted-foreground">
                        {{ t("settings.snippetsFilterNoMatch") }}
                      </td>
                    </tr>
                    <tr v-for="snippet in visibleSnippets" :key="snippet.id" class="border-b last:border-b-0 hover:bg-muted/30" :class="snippet.enabled === false ? 'text-muted-foreground' : ''">
                      <td class="px-3 py-2">
                        <input
                          type="checkbox"
                          class="h-3.5 w-3.5 accent-primary"
                          :checked="selectedSnippetIds.has(snippet.id)"
                          :aria-label="t('settings.snippetsSelectSnippet')"
                          @click="handleSnippetCheckboxClick($event, snippet)"
                          @change="handleSnippetCheckboxChange(snippet, ($event.target as HTMLInputElement).checked)"
                        />
                      </td>
                      <td class="px-3 py-2">{{ snippet.label }}</td>
                      <td class="px-3 py-2">
                        <Badge variant="outline" class="h-5 rounded-md px-1.5 text-[11px] font-mono text-muted-foreground">
                          {{ snippet.prefix }}
                        </Badge>
                      </td>
                      <td class="px-3 py-2">
                        <div class="flex items-center gap-2">
                          <Switch :id="`snippet-enabled-${snippet.id}`" :model-value="snippet.enabled !== false" size="sm" :aria-label="t('settings.snippetsToggle')" @update:model-value="(value: boolean) => setSnippetEnabled(snippet.id, value)" />
                          <Label :for="`snippet-enabled-${snippet.id}`" class="text-xs font-normal text-muted-foreground">
                            {{ snippet.enabled === false ? t("settings.snippetsDisabled") : t("settings.snippetsEnabled") }}
                          </Label>
                        </div>
                      </td>
                      <td class="px-3 py-2 font-mono text-xs text-muted-foreground max-w-[300px] truncate">
                        {{ snippet.body }}
                      </td>
                      <td class="px-3 py-2">
                        <div class="flex items-center gap-1">
                          <Button variant="ghost" size="icon-xs" @click="openEditSnippetDialog(snippet)">
                            <Pencil class="size-3.5" />
                          </Button>
                          <Button variant="ghost" size="icon-xs" @click="confirmDeleteSnippet(snippet)">
                            <Trash2 class="size-3.5" />
                          </Button>
                        </div>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <input ref="snippetsFileInputRef" type="file" accept=".json,.code-snippets,application/json" class="hidden" @change="handleSnippetsFileInputChange" />
            </section>

            <section v-else-if="activeSettingsTab === 'backups'" data-settings-search-id="backups" :class="['py-2', settingsSearchTargetClass('backups')]">
              <ScheduledDatabaseBackupSettings />
            </section>

            <section v-else-if="activeSettingsTab === 'security' && isWeb" data-settings-search-id="security" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('security')]">
              <div class="space-y-3">
                <Label class="text-base">{{ t("auth.changePassword") }}</Label>
                <p class="text-sm text-muted-foreground">
                  {{ t("auth.changePasswordDescription") }}
                </p>
                <PasswordInput v-model="oldPassword" :placeholder="t('auth.oldPassword')" inputClass="h-9" autocomplete="off" />
                <PasswordInput v-model="newPassword" :placeholder="t('auth.newPassword')" inputClass="h-9" autocomplete="off" />
                <PasswordInput v-model="confirmNewPassword" :placeholder="t('auth.confirmPassword')" inputClass="h-9" autocomplete="off" />
                <p v-if="passwordMessage" class="text-xs" :class="passwordError ? 'text-destructive' : 'text-green-500'">
                  {{ passwordMessage }}
                </p>
              </div>

              <div class="border-t border-border/60 pt-5 space-y-3">
                <WebLoginCaptchaSetting />
              </div>

              <div class="border-t border-border/60 pt-5 space-y-3">
                <Label class="text-base">{{ t("auth.logout") }}</Label>
                <p class="text-sm text-muted-foreground">
                  {{ t("auth.logoutDescription") }}
                </p>
                <div>
                  <Button variant="outline" class="gap-2 text-destructive hover:text-destructive" @click="emit('logout')">
                    <LogOut class="h-4 w-4" />
                    {{ t("auth.logout") }}
                  </Button>
                </div>
              </div>
            </section>

            <section v-else-if="activeSettingsTab === 'tunnels'" data-settings-search-id="tunnels" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('tunnels')]">
              <TunnelProfileManager />
            </section>

            <section v-else-if="activeSettingsTab === 'about'" data-settings-search-id="about" :class="['flex flex-col gap-5 py-2', settingsSearchTargetClass('about')]">
              <div class="rounded-lg border p-4">
                <div class="settings-about-section-header flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                  <div class="min-w-0 space-y-1">
                    <Label>{{ t("settings.supportInfoTitle") }}</Label>
                    <p class="text-sm text-muted-foreground">
                      {{ t("settings.supportInfoDescription") }}
                    </p>
                  </div>
                  <div class="settings-about-section-actions flex shrink-0 flex-wrap items-center gap-2">
                    <Button type="button" variant="outline" size="sm" class="shrink-0" :disabled="appSupportInfoLoading && !appSupportInfo" @click="copyAppSupportInfo">
                      <Loader2 v-if="appSupportInfoLoading && !appSupportInfo" class="mr-1 h-3.5 w-3.5 animate-spin" />
                      <CheckCircle2 v-else-if="appSupportInfoCopied" class="mr-1 h-3.5 w-3.5" />
                      <Copy v-else class="mr-1 h-3.5 w-3.5" />
                      {{ appSupportInfoCopied ? t("settings.supportInfoCopied") : t("settings.supportInfoCopy") }}
                    </Button>
                  </div>
                </div>
                <TooltipProvider v-if="appSupportInfoRows.length">
                  <div class="mt-4 grid gap-3 sm:grid-cols-4">
                    <Tooltip v-for="row in appSupportInfoRows" :key="row.key">
                      <TooltipTrigger as-child>
                        <div class="min-w-0 rounded-md bg-muted/30 px-3 py-2" :class="row.tooltip ? 'cursor-help' : ''">
                          <div class="text-xs font-medium text-muted-foreground">
                            {{ row.label }}
                          </div>
                          <div class="mt-1 min-w-0 select-text break-words font-mono text-xs text-foreground">
                            {{ row.value }}
                          </div>
                        </div>
                      </TooltipTrigger>
                      <TooltipContent v-if="row.tooltip" class="max-w-[520px] whitespace-pre-line break-words text-xs leading-relaxed" side="top" align="start" :side-offset="8">
                        {{ row.tooltip }}
                      </TooltipContent>
                    </Tooltip>
                  </div>
                </TooltipProvider>
                <p v-else class="mt-4 text-sm text-muted-foreground">
                  {{ t("settings.supportInfoLoading") }}
                </p>
                <p v-if="appSupportInfoError" class="mt-3 text-xs text-destructive">
                  {{
                    t("settings.supportInfoLoadFailed", {
                      message: appSupportInfoError,
                    })
                  }}
                </p>
              </div>

              <SettingsTransferPanel
                :has-unapplied-changes="hasChanges"
                :build-saved-export-payload="buildSettingsExportPayload"
                :build-applied-export-payload="buildAppliedExportPayload"
                :apply-imported-settings="applyImportedEditorSettings"
                :apply-imported-extras="applyImportedExtras"
                :get-draft-conflict-categories="getDraftConflictCategories"
              />

              <div v-if="!isWeb" class="settings-item flex flex-col gap-3 rounded-md border bg-muted/20 px-3 py-2">
                <div class="flex items-center justify-between gap-4">
                  <div class="space-y-1">
                    <Label for="debug-logging-enabled">{{ t("settings.debugLoggingEnabled") }}</Label>
                    <p class="text-xs text-muted-foreground">
                      {{ t("settings.debugLoggingEnabledDescription") }}
                    </p>
                  </div>
                  <Switch id="debug-logging-enabled" v-model="editDebugLoggingEnabled" />
                </div>
                <div class="flex justify-end gap-2">
                  <Button type="button" variant="outline" size="sm" @click="clearDebugLogs">
                    {{ t("settings.debugLogsClear") }}
                  </Button>
                  <Button type="button" variant="outline" size="sm" @click="copyDebugLogs">
                    {{ debugLogCopied ? t("settings.debugLogsCopied") : t("settings.debugLogsCopy") }}
                  </Button>
                  <Button type="button" variant="outline" size="sm" @click="exportDebugLogs">
                    {{ debugLogDownloaded ? t("settings.debugLogsDownloaded") : t("settings.debugLogsDownload") }}
                  </Button>
                </div>
              </div>
            </section>
          </div>
        </div>
      </div>

      <!--
       * 页脚按钮放在 settings-layout 之外——dialog 变体是第三行网格
       * （grid-rows-[auto_minmax(0,1fr)_auto]），page 变体是 shrink-0 的同级元素——
       * 这样滚动的主体内容永远不会把按钮挤出可视区（issue：界面缩放 ≥165% 时
       * 恢复默认/关闭/应用/应用并关闭 无法点击）。
       -->
      <DialogFooter v-if="hasSettingsApplyFooter(activeSettingsTab as SettingsCategory)" class="shrink-0 mx-0 mb-0 flex-row flex-wrap items-center justify-end gap-2 rounded-none border-t border-border/60 bg-transparent px-0 pb-0 pt-3 sm:flex-row sm:gap-2 [&>button]:w-auto [&>button]:shrink-0">
        <Button variant="outline" @click="resetDefaultsForTab(activeSettingsTab as SettingsCategory)">
          {{ t("settings.resetDefaults") }}
        </Button>
        <!-- 行内冲突说明收进浮层后，“应用为何被禁用”需要一处常驻解释。 -->
        <span v-if="hasBlockingShortcutConflicts" class="inline-flex items-center gap-1.5 text-xs text-destructive">
          <AlertTriangle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          {{ t("settings.shortcutConflictBlocksApply", { count: shortcutConflicts.length, pairs: shortcutConflictPairCount }) }}
        </span>
        <div class="flex-1" />
        <Button variant="outline" @click="closeSettings">
          {{ t("common.close") }}
        </Button>
        <Button :disabled="!hasChanges() || hasApplyBlocker" @click="applySettings">
          {{ t("settings.apply") }}
        </Button>
        <Button :disabled="hasApplyBlocker" @click="applySettingsAndClose">
          {{ t("settings.applyAndClose") }}
        </Button>
      </DialogFooter>

      <DialogFooter v-else-if="activeSettingsTab === 'backups'" class="shrink-0 mx-0 mb-0 flex-row flex-wrap items-center justify-end gap-2 rounded-none border-t border-border/60 bg-transparent px-0 pb-0 pt-3 sm:flex-row sm:gap-2 [&>button]:w-auto [&>button]:shrink-0">
        <Button variant="outline" @click="closeSettings">
          {{ t("common.close") }}
        </Button>
      </DialogFooter>

      <DialogFooter v-else-if="activeSettingsTab === 'security' && isWeb" class="shrink-0 mx-0 mb-0 flex-row flex-wrap items-center justify-end gap-2 rounded-none border-t border-border/60 bg-transparent px-0 pb-0 pt-3 sm:flex-row sm:gap-2 [&>button]:w-auto [&>button]:shrink-0">
        <Button variant="outline" @click="closeSettings">
          {{ t("common.close") }}
        </Button>
        <Button :disabled="changingPassword || !oldPassword || !newPassword || !confirmNewPassword" @click="changePassword">
          {{ t("auth.changePassword") }}
        </Button>
      </DialogFooter>

      <DialogFooter v-else-if="activeSettingsTab === 'about'" class="shrink-0 mx-0 mb-0 flex-row flex-wrap items-center justify-end gap-2 rounded-none border-t border-border/60 bg-transparent px-0 pb-0 pt-3 sm:flex-row sm:gap-2 [&>button]:w-auto [&>button]:shrink-0">
        <Button variant="outline" @click="resetAllDefaults">
          {{ t("settings.resetAllDefaults") }}
        </Button>
        <div class="flex-1" />
        <Button variant="outline" @click="closeSettings">
          {{ t("common.close") }}
        </Button>
        <Button :disabled="!hasChanges() || hasApplyBlocker" @click="applySettings">
          {{ t("settings.apply") }}
        </Button>
        <Button :disabled="hasApplyBlocker" @click="applySettingsAndClose">
          {{ t("settings.applyAndClose") }}
        </Button>
      </DialogFooter>
    </component>

    <!-- Unsaved settings confirmation: guards every close path (Escape, outside click, the X button, and the footer "Close" button) so an unapplied draft is never silently discarded. -->
    <Dialog :open="showUnsavedSettingsCloseConfirm" @update:open="(value: boolean) => !value && cancelUnsavedSettingsClose()">
      <DialogContent class="sm:max-w-[420px]" @interact-outside.prevent>
        <DialogHeader>
          <DialogTitle>{{ t("settings.unsavedChangesCloseTitle") }}</DialogTitle>
        </DialogHeader>
        <p class="text-sm text-muted-foreground">{{ t("settings.unsavedChangesCloseMessage") }}</p>
        <DialogFooter class="gap-2">
          <Button variant="outline" size="sm" @click="cancelUnsavedSettingsClose">
            {{ t("settings.unsavedChangesCloseCancel") }}
          </Button>
          <Button variant="destructive" size="sm" @click="discardUnsavedSettingsAndClose">
            {{ t("settings.unsavedChangesCloseDiscard") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <!-- Theme Customizer Dialog -->
    <ThemeCustomizerDialog v-model:open="showThemeCustomizer" :themes="editCustomThemes" :active-theme-id="editActiveCustomThemeId" @save="handleThemeSave" />
    <DataGridTypeColorSchemeDialog v-model:open="showDataGridTypeColorScheme" :schemes="editDataGridTypeColorSchemes" :active-scheme-id="editActiveDataGridTypeColorSchemeId" @change="handleDataGridTypeColorSchemeChange" />

    <!-- Snippet Add/Edit Dialog -->
    <Dialog :open="snippetDialogOpen" @update:open="snippetDialogOpen = $event">
      <DialogContent class="sm:max-w-[500px]">
        <DialogHeader>
          <DialogTitle>
            {{ snippetEditingId ? t("settings.snippetsEditTitle") : t("settings.snippetsAddTitle") }}
          </DialogTitle>
        </DialogHeader>
        <div class="flex flex-col gap-4 py-2">
          <div class="flex flex-col gap-1.5">
            <Label for="snippet-label">{{ t("settings.snippetsLabel") }}</Label>
            <Input id="snippet-label" v-model="snippetForm.label" :placeholder="t('settings.snippetsLabelPlaceholder')" />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="snippet-prefix">{{ t("settings.snippetsPrefix") }}</Label>
            <Input id="snippet-prefix" v-model="snippetForm.prefix" :placeholder="t('settings.snippetsPrefixPlaceholder')" />
            <p v-if="snippetFormPrefixError" class="text-xs text-destructive">
              {{ snippetFormPrefixError }}
            </p>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="snippet-body">{{ t("settings.snippetsBody") }}</Label>
            <textarea
              id="snippet-body"
              v-model="snippetForm.body"
              :placeholder="t('settings.snippetsBodyPlaceholder')"
              rows="6"
              class="flex min-h-[120px] w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm font-mono shadow-sm placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
            />
          </div>
        </div>
        <DialogFooter>
          <Button variant="outline" @click="snippetDialogOpen = false">{{ t("settings.cancel") }}</Button>
          <Button @click="saveSnippet">{{ t("settings.save") }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <!-- SQL Shortcut Add/Edit Dialog -->
    <Dialog :open="sqlShortcutDialogOpen" @update:open="sqlShortcutDialogOpen = $event">
      <DialogContent class="sm:max-w-[600px]">
        <DialogHeader>
          <DialogTitle>
            {{ sqlShortcutEditingId ? t("settings.sqlShortcutsEditTitle") : t("settings.sqlShortcutsAddTitle") }}
          </DialogTitle>
        </DialogHeader>
        <div class="flex flex-col gap-4 py-2">
          <div class="flex flex-col gap-1.5">
            <Label for="sql-shortcut-label">{{ t("settings.sqlShortcutsLabel") }}</Label>
            <Input v-if="!sqlShortcutFormIsBuiltin" id="sql-shortcut-label" v-model="sqlShortcutForm.label" :placeholder="t('settings.sqlShortcutsLabelPlaceholder')" />
            <Input v-else id="sql-shortcut-label" :model-value="sqlShortcutFormBuiltinLabel" readonly class="bg-muted" />
            <p v-if="sqlShortcutFormLabelError" class="text-xs text-destructive">
              {{ sqlShortcutFormLabelError }}
            </p>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="sql-shortcut-binding">{{ t("settings.shortcutPressShortcut") }}</Label>
            <div class="flex items-center gap-2">
              <input
                id="sql-shortcut-binding"
                data-sql-shortcut-input="dialog"
                :value="editingSqlShortcutInputId === 'dialog' ? '' : formatShortcutPill(sqlShortcutForm.shortcut)"
                :style="{ width: editingSqlShortcutInputId === 'dialog' ? shortcutPressShortcutInputWidth : `${Math.max(4, formatShortcutPill(sqlShortcutForm.shortcut).length + 3)}ch` }"
                readonly
                :placeholder="t('settings.shortcutPressShortcut')"
                class="h-8 w-auto min-w-12 max-w-64 shrink-0 cursor-default rounded-[6px] border border-input bg-muted px-2.5 text-center font-mono text-[13px] font-semibold text-foreground/75 shadow-inner outline-none selection:bg-transparent placeholder:text-muted-foreground"
                :class="editingSqlShortcutInputId === 'dialog' ? 'max-w-64 cursor-text border-border/80 bg-background text-left text-foreground shadow-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/35' : ''"
                @keydown="(event: KeyboardEvent) => onSqlShortcutBindingKeydown('dialog', event)"
              />
              <Button v-if="editingSqlShortcutInputId !== 'dialog'" type="button" variant="ghost" size="icon" class="h-8 w-8 shrink-0" :aria-label="t('settings.shortcutPressShortcut')" @click="focusSqlShortcutInput('dialog')">
                <Pencil class="h-4 w-4" />
              </Button>
              <Button v-else type="button" variant="ghost" size="sm" class="h-8 shrink-0 px-2 text-sm font-medium text-muted-foreground hover:text-foreground" @click="cancelSqlShortcutInputEdit">
                {{ t("settings.cancel") }}
              </Button>
              <Button v-if="sqlShortcutForm.shortcut" type="button" variant="ghost" size="icon" class="h-8 w-8 shrink-0 text-muted-foreground hover:text-destructive" :aria-label="t('settings.shortcutClear')" @click="clearSqlShortcutBinding">
                <X class="h-4 w-4" />
              </Button>
            </div>
          </div>

          <!-- Built-in select-limit: row count + dialect preview -->
          <template v-if="sqlShortcutFormIsBuiltin && sqlShortcutForm.kind === 'select-limit'">
            <div class="flex flex-col gap-1.5">
              <Label for="sql-shortcut-limit">{{ t("settings.sqlShortcutsLimit") }}</Label>
              <Input id="sql-shortcut-limit" type="number" min="1" max="2147483647" v-model.number="sqlShortcutForm.limit" class="w-32" />
            </div>
            <div class="flex flex-col gap-1.5">
              <div class="flex items-center justify-between gap-2">
                <Label>{{ t("settings.sqlShortcutsPreview") }}</Label>
                <Select v-model="sqlShortcutPreviewDatabaseType">
                  <SelectTrigger class="h-8 w-[160px]">
                    <SelectValue :placeholder="t('settings.sqlShortcutsPreviewDatabase')" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem v-for="dbType in dbTypeOptions" :key="dbType" :value="dbType">
                      {{ dbTypeLabel(dbType) }}
                    </SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <pre class="overflow-x-auto whitespace-pre-wrap rounded-md border bg-muted/30 px-3 py-2 font-mono text-xs leading-relaxed">{{ sqlShortcutFormPreviewSql }}</pre>
              <p class="text-xs text-muted-foreground">{{ t("settings.sqlShortcutsSelectLimitHint") }}</p>
            </div>
          </template>

          <!-- Built-in count: read-only SQL -->
          <div v-else-if="sqlShortcutFormIsBuiltin" class="flex flex-col gap-1.5">
            <Label>{{ t("settings.sqlShortcutsSql") }}</Label>
            <pre class="overflow-x-auto whitespace-pre-wrap rounded-md border bg-muted/30 px-3 py-2 font-mono text-xs leading-relaxed">{{ sqlShortcutForm.sql }}</pre>
            <p class="text-xs text-muted-foreground">
              {{ t("settings.sqlShortcutsVariableHint", { token: SQL_SHORTCUT_TABLE_TOKEN }) }}
            </p>
          </div>

          <!-- Custom add/edit: databases + SQL (optional per-DB body) -->
          <template v-else>
            <div class="flex flex-col gap-1.5">
              <Label>{{ t("settings.sqlShortcutsDatabaseTypes") }}</Label>
              <div class="flex flex-wrap items-center gap-2">
                <Popover :open="sqlShortcutDatabaseTypesOpen" @update:open="(open) => (sqlShortcutDatabaseTypesOpen = open)">
                  <PopoverTrigger as-child>
                    <Button type="button" variant="outline" size="sm" class="h-8">
                      {{ sqlShortcutForm.databaseTypes.length === 0 ? t("settings.sqlShortcutsDatabaseTypesAll") : t("settings.sqlShortcutsDatabaseTypesSelected", { count: sqlShortcutForm.databaseTypes.length }) }}
                      <ChevronDown class="ml-1 h-3.5 w-3.5 opacity-60" />
                    </Button>
                  </PopoverTrigger>
                  <PopoverContent align="start" class="w-64 p-2">
                    <button type="button" class="mb-1 flex w-full items-center gap-2 rounded-sm px-1 py-1 text-xs hover:bg-muted" @click="clearSqlShortcutDatabaseTypes">
                      <div class="flex h-4 w-4 shrink-0 items-center justify-center rounded-sm border" :class="sqlShortcutForm.databaseTypes.length === 0 ? 'border-primary bg-primary text-primary-foreground' : ''">
                        <Check v-if="sqlShortcutForm.databaseTypes.length === 0" class="h-3 w-3" />
                      </div>
                      {{ t("settings.sqlShortcutsDatabaseTypesAll") }}
                    </button>
                    <div class="max-h-48 overflow-auto border-t border-border/60 pt-1">
                      <button v-for="dbType in dbTypeOptions" :key="dbType" type="button" class="flex w-full items-center gap-2 rounded-sm px-1 py-1 text-xs hover:bg-muted" @click="toggleSqlShortcutDatabaseType(dbType)">
                        <div class="flex h-4 w-4 shrink-0 items-center justify-center rounded-sm border" :class="sqlShortcutForm.databaseTypes.includes(dbType) ? 'border-primary bg-primary text-primary-foreground' : ''">
                          <Check v-if="sqlShortcutForm.databaseTypes.includes(dbType)" class="h-3 w-3" />
                        </div>
                        {{ dbTypeLabel(dbType) }}
                      </button>
                    </div>
                  </PopoverContent>
                </Popover>
              </div>
              <p class="text-xs text-muted-foreground">{{ t("settings.sqlShortcutsDatabaseTypesHint") }}</p>
            </div>
            <div class="flex flex-col gap-1.5">
              <div class="flex items-center justify-between gap-2">
                <Label for="sql-shortcut-sql">{{ t("settings.sqlShortcutsSql") }}</Label>
                <div v-if="sqlShortcutForm.databaseTypes.length > 0" class="flex items-center gap-2">
                  <Select :model-value="sqlShortcutForm.editingDatabaseType || sqlShortcutForm.databaseTypes[0]" @update:model-value="(value) => onSqlShortcutEditingDatabaseTypeChange((value as DatabaseType) || '')">
                    <SelectTrigger class="h-8 w-[160px]">
                      <SelectValue :placeholder="t('settings.sqlShortcutsSqlDatabase')" />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem v-for="dbType in sqlShortcutForm.databaseTypes" :key="dbType" :value="dbType">
                        {{ dbTypeLabel(dbType) }}
                      </SelectItem>
                    </SelectContent>
                  </Select>
                  <Button type="button" variant="outline" size="sm" class="h-8 shrink-0" @click="applySqlShortcutSqlToAllSelected">
                    {{ t("settings.sqlShortcutsApplySqlToAllSelected") }}
                  </Button>
                </div>
              </div>
              <textarea
                id="sql-shortcut-sql"
                v-model="sqlShortcutForm.body"
                :placeholder="t('settings.sqlShortcutsSqlPlaceholder')"
                rows="6"
                class="flex min-h-[120px] w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm font-mono shadow-sm placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              />
              <p class="text-xs text-muted-foreground">
                {{ t("settings.sqlShortcutsVariableHint", { token: SQL_SHORTCUT_TABLE_TOKEN }) }}
              </p>
            </div>
          </template>
        </div>
        <DialogFooter>
          <Button variant="outline" @click="sqlShortcutDialogOpen = false">{{ t("settings.cancel") }}</Button>
          <Button @click="saveSqlShortcut">{{ t("settings.save") }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <!-- Hidden mirror of the shortcut-capture placeholder: measured to size
         the capture inputs (#9144). Carries the same box + typography classes
         as those inputs (font-mono text-[13px] font-semibold px-2.5 border) so
         its border-box width is exactly what they need, including font-fallback
         advances and letter-spacing that char-count arithmetic cannot predict. -->
    <span ref="shortcutPlaceholderMirrorRef" aria-hidden="true" class="invisible pointer-events-none absolute top-0 left-0 h-0 max-w-64 overflow-hidden whitespace-pre rounded-[6px] border px-2.5 font-mono text-[13px] font-semibold">{{ shortcutPressShortcutLabel }}</span>
  </component>
</template>

<style>
/* The settings search is a search field, so WebKit draws its own cancel
   button and decoration glyph; the dialog already renders its own search icon
   and clear button, so hide the native ones to avoid doubling them. */
[data-settings-global-search]::-webkit-search-cancel-button,
[data-settings-global-search]::-webkit-search-decoration {
  display: none;
}

@media (min-width: 1024px) {
  .settings-layout {
    flex-direction: row !important;
  }

  .settings-category-nav {
    width: 10rem !important;
    flex-direction: column !important;
    overflow-x: hidden !important;
    overflow-y: auto !important;
    border-bottom-width: 0 !important;
    border-right: 1px solid var(--border) !important;
    padding-bottom: 0 !important;
    padding-right: 0.75rem !important;
  }

  .settings-category-button {
    width: 100% !important;
    text-align: left !important;
  }
}

.settings-appearance-top-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  column-gap: 0.75rem;
  row-gap: 1rem;
}

.settings-appearance-section {
  container-type: inline-size;
}

.settings-appearance-field > * + * {
  margin-top: 0.5rem;
}

.settings-appearance-group > * + * {
  margin-top: 0.625rem;
}

.settings-appearance-button-row {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.settings-appearance-choice-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.625rem;
}

.settings-appearance-theme-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.75rem;
}

@container (max-width: 34rem) {
  .settings-appearance-theme-grid {
    grid-template-columns: 1fr;
  }
}

@container (max-width: 36rem) {
  .settings-icon-theme-grid {
    grid-template-columns: 1fr;
  }
}

.settings-option-stack > * + * {
  margin-top: 0.625rem;
}

.settings-item:not(.settings-item-disabled):not(.opacity-50) {
  transition:
    background-color 150ms ease-out,
    border-color 150ms ease-out;
}

.settings-item:not(.settings-item-disabled):not(.opacity-50):hover {
  border-color: var(--muted-foreground);
  background-color: var(--muted);
}

@supports (background: color-mix(in oklab, black, white)) {
  .settings-item:not(.settings-item-disabled):not(.opacity-50):hover {
    border-color: color-mix(in oklab, var(--border) 80%, var(--muted-foreground));
    background-color: color-mix(in oklab, var(--muted) 40%, var(--background));
  }
}

.settings-editor-live-preview {
  border-bottom: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  background: var(--background);
}

.settings-editor-live-preview-surface {
  max-height: min(16rem, 34vh);
  overflow: auto;
}

.settings-mcp-config-tabs {
  scrollbar-width: thin;
  scrollbar-color: color-mix(in oklab, var(--muted-foreground) 22%, transparent) transparent;
}

.settings-mcp-config-tabs:hover {
  scrollbar-color: color-mix(in oklab, var(--muted-foreground) 38%, transparent) transparent;
}

.settings-mcp-config-tabs::-webkit-scrollbar {
  height: 3px;
}

.settings-mcp-config-tabs::-webkit-scrollbar-track {
  background: transparent;
}

.settings-mcp-config-tabs::-webkit-scrollbar-thumb {
  border-radius: 9999px;
  background: color-mix(in oklab, var(--muted-foreground) 22%, transparent);
}

.settings-mcp-config-tabs:hover::-webkit-scrollbar-thumb {
  background: color-mix(in oklab, var(--muted-foreground) 38%, transparent);
}

/*
 * 快捷键页签的分组与冲突呈现。
 *
 * 跨作用域同键只给一条细琥珀边作为定位线索（不做光晕）：不同作用域共用组合是
 * 有意的设计（find / focusSearch 默认都是 Mod+F），把它渲染成错误会让用户去改
 * 本来无需处理的键；光晕留给悬停，避免十几行同时发光。
 *
 * 写在这里而不是用 Tailwind 的 border-warning/45，是因为基类里的
 * border-transparent 与它同为单类选择器，谁生效取决于样式表顺序而不是 class
 * 书写顺序；aria-invalid 那条能工作是因为变体在生成顺序上排在基类之后。
 * `:not([aria-invalid="true"])` 保证阻断性冲突（红）优先于提示（琥珀）。
 */
/* Animate only the body: clipping the section would break its sticky header.
   Fractional grid rows follow the content height and reverse smoothly on rapid toggles. */
.settings-shortcut-drawer {
  display: grid;
  grid-template-rows: 0fr;
  opacity: 0;
  visibility: hidden;
  transition:
    grid-template-rows 340ms cubic-bezier(0.22, 1, 0.36, 1),
    opacity 240ms ease;
}

.settings-shortcut-drawer--expanded {
  grid-template-rows: 1fr;
  opacity: 1;
  visibility: visible;
  transition-duration: 650ms, 420ms;
}

.settings-shortcut-drawer-inner {
  min-height: 0;
  overflow: hidden;
  perspective: 900px;
}

/* Let each shortcut row arrive just after the previous one. The drawer still
   controls the overall height, while these transitions provide the staged,
   drawer-like reveal without delaying long groups excessively. */
.settings-shortcut-drawer-inner > .settings-shortcut-row {
  opacity: 0;
  transform: perspective(700px) rotateX(-72deg) translateY(-6px) scaleY(0.86);
  transform-origin: top center;
  backface-visibility: hidden;
  will-change: opacity, transform;
  transition:
    opacity 240ms ease,
    transform 320ms cubic-bezier(0.22, 1, 0.36, 1);
  transition-delay: 0ms;
}

.settings-shortcut-drawer--expanded .settings-shortcut-drawer-inner > .settings-shortcut-row {
  opacity: 1;
  transform: perspective(700px) rotateX(0deg) translateY(0) scaleY(1);
  transition-duration: 420ms, 650ms;
  transition-delay: min(calc(var(--shortcut-row-index) * 85ms), 850ms);
}

.settings-shortcut-chevron {
  transition: transform 340ms cubic-bezier(0.22, 1, 0.36, 1);
}

.settings-shortcut-chevron--expanded {
  transform: rotate(180deg);
}

@media (prefers-reduced-motion: reduce) {
  .settings-shortcut-drawer,
  .settings-shortcut-chevron,
  .settings-shortcut-drawer-inner > .settings-shortcut-row {
    transition: none;
  }
}

.settings-shortcut-row[data-cross-scope="true"] .settings-shortcut-pill:not([aria-invalid="true"]) {
  border-color: color-mix(in srgb, var(--warning) 45%, transparent);
}

/* 阻断性冲突行常显“改键 / 恢复默认”两个修复入口；清除按钮与普通行一致随悬停出现，
   不在有问题的行上堆叠常驻控件。 */
.settings-shortcut-row[data-conflict="true"] .settings-shortcut-action-button--fix {
  opacity: 1;
}

html.dbx-legacy-webview .settings-shortcut-row:hover .settings-shortcut-action-button,
html.dbx-legacy-webview .settings-shortcut-row:focus-within .settings-shortcut-action-button {
  opacity: 1 !important;
}

html.dbx-legacy-webview .settings-layout [data-slot="select-trigger"][data-size="default"]:not(.h-7) {
  height: 2rem !important;
  min-height: 2rem !important;
  box-sizing: border-box !important;
}

html.dbx-legacy-webview .settings-layout [data-slot="select-trigger"].h-9 {
  height: 2rem !important;
  min-height: 2rem !important;
  box-sizing: border-box !important;
}

html.dbx-legacy-webview .settings-layout [data-slot="select-trigger"][data-size="sm"],
html.dbx-legacy-webview .settings-layout [data-slot="select-trigger"].h-7 {
  height: 1.75rem !important;
  min-height: 1.75rem !important;
  box-sizing: border-box !important;
}

html.dbx-legacy-webview .settings-layout .settings-shortcut-row {
  grid-template-columns: minmax(0, 1fr) auto !important;
  align-items: center !important;
  column-gap: 0.75rem !important;
}

html.dbx-legacy-webview .settings-layout .settings-shortcut-label {
  align-self: center !important;
}

html.dbx-legacy-webview .settings-layout .settings-shortcut-actions {
  justify-self: end !important;
  align-self: center !important;
  text-align: right !important;
}

html.dbx-legacy-webview .settings-layout .settings-shortcut-controls {
  display: flex !important;
  flex-direction: row !important;
  align-items: center !important;
  justify-content: flex-end !important;
  gap: 0.375rem !important;
}

html.dbx-legacy-webview .settings-layout .settings-export-number-input {
  height: 2rem !important;
  min-height: 2rem !important;
  padding-top: 0.25rem !important;
  padding-bottom: 0.25rem !important;
  line-height: 1.25rem !important;
  font-variant-numeric: tabular-nums;
}

html.dbx-legacy-webview .settings-layout .settings-export-number-input::-webkit-inner-spin-button,
html.dbx-legacy-webview .settings-layout .settings-export-number-input::-webkit-outer-spin-button {
  -webkit-appearance: inner-spin-button !important;
  appearance: auto !important;
  min-height: 1.5rem !important;
  opacity: 1 !important;
}

html.dbx-legacy-webview .settings-layout .settings-mcp-config-tabs {
  display: flex !important;
  flex-direction: row !important;
  align-items: center !important;
  justify-content: flex-start !important;
  gap: 0.25rem !important;
  overflow-x: auto !important;
  overflow-y: hidden !important;
  white-space: nowrap !important;
}

html.dbx-legacy-webview .settings-layout .settings-mcp-config-tab {
  display: inline-flex !important;
  flex: 0 0 auto !important;
  width: max-content !important;
  min-width: max-content !important;
  max-width: none !important;
  padding-left: 0.625rem !important;
  padding-right: 0.625rem !important;
  white-space: nowrap !important;
}

html.dbx-legacy-webview .settings-ai-back-button {
  margin-left: -0.625rem !important;
}

html.dbx-legacy-webview .settings-about-section-header {
  display: flex !important;
  flex-direction: row !important;
  align-items: flex-start !important;
  justify-content: space-between !important;
  gap: 0.75rem !important;
}

html.dbx-legacy-webview .settings-about-section-actions {
  display: flex !important;
  flex-wrap: wrap !important;
  align-items: center !important;
  justify-content: flex-end !important;
  margin-left: auto !important;
  gap: 0.5rem !important;
}

@media (max-width: 640px) {
  html.dbx-legacy-webview .settings-about-section-header {
    flex-direction: column !important;
  }

  html.dbx-legacy-webview .settings-about-section-actions {
    justify-content: flex-start !important;
    margin-left: 0 !important;
  }
}

@media (max-width: 760px) {
  .settings-appearance-top-grid,
  .settings-appearance-theme-grid,
  .settings-appearance-choice-grid {
    grid-template-columns: 1fr;
  }
}
</style>
