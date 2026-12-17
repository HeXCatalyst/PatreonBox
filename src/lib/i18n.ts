import { useSettings } from "../features/settings/SettingsContext";

export type Language = 'zh' | 'en';

export interface Translations {
  common: {
    cancel: string;
    unknownDate: string;
  };
  sidebar: {
    syncSubscriptionsTooltip: string;
    searchPlaceholder: string;
    filterAll: string;
    filterFree: string;
    filterPaid: string;
    filterUnsubscribed: string;
    starred: string;
    allCreators: string;
    pinnedHeading: (count: number) => string;
    subscriptionsHeading: (count: number) => string;
    settings: string;
    downloads: string;
    search: string;
    unpin: string;
    pin: string;
    delete: string;
    unsubscribedTag: string;
    paidTag: string;
    deleteConfirmTitle: (name: string) => string;
    deleteConfirmDesc: string;
    confirmDelete: string;
    statusScraping: string;
    statusScrapeError: string;
    statusSaving: string;
    statusSynced: (count: number) => string;
    statusDbError: (msg: string) => string;
    statusError: (msg: string) => string;
    syncBannerWarning: string;
  };
  postList: {
    starredHeading: (count: number) => string;
    modeNormalBare: string;
    modeFullBare: string;
    syncingLabel: (modeLabel: string, progress: number, total: string) => string;
    syncingPostsLabel: string;
    downloadingImagesLabel: string;
    pause: string;
    cancel: string;
    downloadingImages: (progress: number, total: string) => string;
    maxPostsTooltip: string;
    onlyNewPosts: string;
    onlyNewPostsTooltip: string;
    modeNormal: string;
    modeFull: string;
    modeNormalDesc: string;
    modeFullDesc: string;
    resume: (done: number) => string;
    resync: string;
    resumeDownload: (done: number, total: string) => string;
    assets: string;
    failedCount: (n: number) => string;
    clearDataTooltip: string;
    searchPlaceholder: string;
    filter: string;
    noStarredPosts: string;
    noPostsFound: string;
    selectCreator: string;
    starredEmptyHint: string;
    notSyncedHint: string;
    chooseCreatorHint: string;
    syncing: string;
    syncNow: string;
    removeFromStarred: string;
    addToStarred: string;
    prev: string;
    next: string;
    jumpToPageTooltip: string;
    clearDataTitle: (name?: string) => string;
    clearDataDesc: (count: number) => string;
    clearDataConfirm: string;
  };
  readingView: {
    noSelection: string;
    selectPostHint: string;
    original: string;
    removeFromStarred: string;
    addToStarred: string;
    imagePostHint: string;
    noTextContent: string;
    savedToDownloads: string;
    audioHeading: (count: number) => string;
    videoHeading: (count: number) => string;
    openInSystem: string;
    saveToDownloads: string;
    notDownloaded: string;
    attachmentsHeading: (count: number) => string;
    save: string;
  };
  filterPanel: {
    free: string;
    presetAll: string;
    preset7d: string;
    preset30d: string;
    presetYear: string;
    presetCustom: string;
    publishDate: string;
    from: string;
    to: string;
    paidTier: string;
    all: string;
  };
  imageGallery: {
    imagesHeading: (count: number) => string;
    small: string;
    large: string;
    saveToDownloads: string;
  };
  thumbnails: {
    regenerateButton: string;
    backfillProgress: (done: number, total: number) => string;
    backfillDone: string;
    backfillFailed: (failed: number) => string;
  };
  lightbox: {
    zoomOut: string;
    resetZoom: string;
    zoomIn: string;
    restoreZoom: string;
    properties: string;
    publishedAt: (date: string) => string;
    downloadedAt: (date: string) => string;
    saveToDownloads: string;
    close: string;
    fullscreen: string;
    exitFullscreen: string;
  };
  comments: {
    heading: (n: number) => string;
    refresh: string;
    backfillProgress: (done: number, total: number) => string;
    loading: string;
    empty: string;
    notLoaded: string;
    error: string;
    unknownAuthor: string;
    authorBadge: string;
    openProfile: string;
  };
  favorites: {
    title: string;
    mediaTab: string;
    postsTab: string;
    countMedia: (n: number) => string;
    countPosts: (n: number) => string;
    filterCreator: string;
    allCreators: string;
    sortBy: string;
    thumbnailSize: string;
    sortName: (k: string) => string;
    asc: string;
    desc: string;
    emptyMedia: string;
    emptyPosts: string;
  };
  perfHud: {
    title: string;
    fps: string;
    frame: string;
    heap: string;
    pressure: string;
    processSection: string;
    rss: string;
    cpu: string;
    collapse: string;
    expand: string;
    close: string;
    settingLabel: string;
  };
  downloads: {
    backToLibrary: string;
    heading: string;
    countDownloading: (n: number) => string;
    countQueued: (n: number) => string;
    countFailed: (n: number) => string;
    countPaused: (n: number) => string;
    pauseAll: string;
    resumeAll: string;
    retryAllFailed: string;
    cancelAll: string;
    retry: string;
    remove: string;
    sectionDownloading: string;
    sectionQueued: string;
    sectionFailed: string;
    sectionPaused: string;
    pausedLabel: string;
    sectionCompleted: string;
    clearCompleted: string;
    empty: string;
    network: string;
    diskWrite: string;
    window: string;
    stalled: (secs: number) => string;
    collapseMonitor: string;
    expandMonitor: string;
    etaLeft: (t: string) => string;
    /** Queued rows hidden by the render cap: "+N more queued". */
    moreQueued: (n: number) => string;
    queuedDash: string;
    /** Primary copy per failure kind (see downloadFailure.ts). */
    errorNetwork: string;
    errorRegistrationFailed: string;
    errorRegistrationMissing: string;
    errorFileMissing: string;
    /** Shown for registration failures: retry re-registers, it won't re-download. */
    retryReRegisterHint: string;
    /** A rejected command (retry/cancel) must be visible, not just console-logged. */
    actionError: string;
    dismissError: string;
    /** A "retry all failed" run that recovered some assets but not all. */
    retryPartial: (recovered: number, failed: number) => string;
    /** Failures recorded in the library by a previous run (no row in memory). */
    recordedFailures: (n: number) => string;
  };
  mediaView: {
    postsTab: string;
    mediaTab: string;
    count: (n: number) => string;
    newestFirst: string;
    oldestFirst: string;
    jumpToMonth: string;
    wheelDone: string;
    favorite: string;
    unfavorite: string;
    kindName: (k: string) => string;
    scrollToTop: string;
    scrollToBottom: string;
    loading: string;
    empty: string;
    select: string;
    cancel: string;
    selectedCount: (n: number) => string;
    deleteSelected: string;
    deleteConfirmTitle: (n: number) => string;
    deleteConfirmDesc: string;
    deletePermanent: string;
    deleteFailed: string;
    deletePartial: (cleared: number, files: number, records: number, thumbs: number) => string;
  };
  selfCheck: {
    heading: string;
    description: string;
    run: string;
    running: string;
    copy: string;
    copied: string;
    checks: {
      data_dir: string;
      images_dir: string;
      downloads_dir: string;
      database: string;
      proxy: string;
      system_info: string;
      patreon_connectivity: string;
    };
  };
  backup: {
    title: string;
    intro: string;
    privacy: string;
    backup: string;
    restore: string;
    rollback: string;
    chooseBackup: string;
    chooseTarget: string;
    chooseEmpty: string;
    preferences: string;
    preview: string;
    confirm: string;
    restart: string;
    restartHint: string;
    warning: string;
    source: string;
    target: string;
    space: string;
    local: string;
    insufficient: string;
    missing: string;
    unregistered: string;
    complete: string;
    partial: string;
    readonly: string;
    prepare: string;
    inventory: string;
    records: string;
    verify: string;
    copy: string;
    finish: string;
    cancelled: string;
    cancelling: string;
    close: string;
    switched: string;
    error: string;
    created: string;
    partialHint: string;
    counts: string;
  };
  reading: {
    heading: string;
    history: string;
    all: string;
    pending: string;
    unread: string;
    reading: string;
    read: string;
    markRead: string;
    markUnread: string;
    markAll: string;
    resetAll: string;
    bulkRead: string;
    bulkUnread: string;
    resume: string;
    restart: string;
    noImage: string;
    search: string;
    empty: string;
    forget: string;
    clear: string;
    confirmClear: string;
    confirm: string;
    private: string;
    privateHint: string;
    auto: string;
    autoHint: string;
    delay: string;
    delayHint: string;
    save: string;
    saveHint: string;
    record: string;
    recordHint: string;
    keep: string;
    keepHint: string;
    forever: string;
    backup: string;
    backupHint: string;
    excluded: string;
    included: string;
    failed: string;
    loadError: string;
    settingsError: string;
    demo: string;
    filter: string;
    anyCreator: string;
    remove: string;
    emptyHistory: string;
    more: string;
    fromImage: string;
    disabled: string;
    disabledHistory: string;
    seconds: (n: number) => string;
    days: (n: number) => string;
  };
  settingsNav: {
    account: string;
    sync: string;
    network: string;
    storage: string;
    migration: string;
    appearance: string;
    language: string;
    about: string;
    developer: string;
    history: string;
    backToLibrary: string;
  };
  migrationHistory: {
    heading: string;
    desc: string;
    empty: string;
    clearButton: string;
    statusRunning: string;
    statusSuccess: string;
    statusFailed: string;
    statusRolledBack: string;
    restoreDefault: string;
    toCustom: string;
    files: (n: string | number) => string;
  };
  settingsHistory: {
    heading: string;
    desc: string;
    empty: string;
    clearButton: string;
    rebuildIndexLabel: string;
    rebuildIndexDesc: string;
    rebuildButton: string;
    rebuildDone: string;
    subscriptionsTarget: string;
    postsImported: (n: number) => string;
    creatorsScanned: (n: number) => string;
    statusRunning: string;
    statusSuccess: string;
    statusFailed: string;
    statusCancelled: string;
    statusInterrupted: string;
  };
  search: {
    placeholder: string;
    heading: string;
    empty: string;
    noResults: (q: string) => string;
    resultsCount: (n: number) => string;
  };
  workbench: {
    flipHint: string;
    zen: string;
    zenExit: string;
    syncPosts: string;
    downloadAssets: string;
    noPosts: string;
  };
  timeline: {
    heading: string;
    empty: string;
    pick: string;
    openInWorkbench: string;
  };
  commandPalette: {
    placeholder: string;
    groupCreators: string;
    groupPosts: string;
    groupCommands: string;
    empty: string;
    cmdSyncAll: string;
    cmdDownloads: string;
    cmdSettings: string;
    cmdBackfillComments: string;
    cmdBackfillCommentsAll: string;
    cmdSearch: string;
  };
  settingsAccount: {
    heading: string;
    creator: string;
    patron: string;
    logout: string;
    notLoggedIn: string;
    connectHint: string;
    loginButton: string;
    followedHeading: (total: number, paid: number) => string;
    lastSynced: (date: string) => string;
    demoModeHidden: string;
  };
  settingsAppearance: {
    heading: string;
    themeLabel: string;
    themeDesc: string;
    dark: string;
    light: string;
    system: string;
    panelWidthLabel: string;
    panelWidthValue: (sidebar: number, postList: number) => string;
    restoreDefault: string;
    layoutLabel: string;
    layoutDesc: string;
    layoutClassic: string;
    layoutWorkbench: string;
    colorThemeLabel: string;
    colorThemeDesc: string;
    themeName: (ct: string) => string;
  };
  settingsNetwork: {
    heading: string;
    proxyModeLabel: string;
    proxyModeDesc: string;
    auto: string;
    manual: string;
    off: string;
    manualAddrLabel: string;
    manualAddrFormat: string;
  };
  settingsStorage: {
    heading: string;
    dataDirLabel: string;
    openInFinder: string;
    storageUsedLabel: string;
    deleteModeLabel: string;
    deleteModeDesc: string;
    deleteModeTrash: string;
    deleteModeDirect: string;
    database: (size: string) => string;
    images: (size: string) => string;
    total: (size: string) => string;
    calculating: string;
    clearAllLabel: string;
    clearAllDesc: string;
    clearButton: string;
    clearDialogTitle: string;
    clearDialogDesc: string;
    cancel: string;
    clearAll: string;
    imagesDirLabel: string;
    imagesDirDefault: string;
    changeFolderButton: string;
    restoreDefaultButton: string;
    migrationCopying: string;
    migrationVerifying: string;
    migrationDone: string;
    migrationFailed: (msg: string) => string;
    migrationPendingDownloads: string;
    verifyModeLabel: string;
    verifyModeSize: string;
    verifyModeHash: string;
    lastMigrationLabel: string;
    migrationFilesUnit: string;
    viewAllMigrations: string;
  };
  settingsSync: {
    heading: string;
    maxPostsLabel: string;
    maxPostsDesc: string;
    defaultModeLabel: string;
    defaultModeDesc: string;
    modeNormal: string;
    modeFull: string;
    timeoutLabel: string;
    timeoutDesc: string;
    concurrencyLabel: string;
    concurrencyDesc: string;
    commentConcurrencyLabel: string;
    commentConcurrencyDesc: string;
    retriesLabel: string;
    retriesDesc: string;
    delayLabel: string;
    delayDesc: string;
    msUnit: string;
    jitterLabel: string;
    jitterDesc: string;
    msCapUnit: string;
    assetDownloadHeading: string;
    assetDownloadDesc: string;
    imagesLabel: string;
    imagesDesc: string;
    audioLabel: string;
    audioDesc: string;
    attachmentsLabel: string;
    attachmentsDesc: string;
  };
  settingsAbout: {
    heading: string;
    appVersion: string;
    database: string;
    debugMode: string;
    debugOutputLabel: string;
    debugModeTerminal: string;
    debugModeInherit: string;
    debugModeNone: string;
    demoMode: string;
    sampleNotifications: string;
    sampleNotificationsButton: string;
  };
  settingsLanguage: {
    heading: string;
    description: string;
    chinese: string;
    english: string;
  };
  notifications: {
    title: string;
    open: string;
    empty: string;
    emptyHint: string;
    markAllRead: string;
    clearAll: string;
    dismiss: string;
    close: string;
    repeat: (count: number) => string;
    justNow: string;
    minutesAgo: (n: number) => string;
    hoursAgo: (n: number) => string;
    daysAgo: (n: number) => string;
    actionOpenDownloads: string;
    actionOpenCreator: string;
    actionOpenSettings: string;
    actionRetry: string;
    postSyncFailed: string;
    postSyncPartial: (failed: number) => string;
    postSyncDone: (count: number) => string;
    imageDownloadFailed: string;
    imageDownloadPartial: (failed: number) => string;
    imageDownloadDone: (count: number) => string;
    commentFetchFailed: string;
    commentFetchPartial: (failed: number) => string;
    commentFetchDone: (count: number) => string;
    subscriptionSyncFailed: string;
  };
}

const zh: Translations = {
  common: {
    cancel: '取消',
    unknownDate: '未知日期',
  },
  sidebar: {
    syncSubscriptionsTooltip: '同步订阅',
    searchPlaceholder: '搜索创作者...',
    filterAll: '全部',
    filterFree: '免费',
    filterPaid: '付费',
    filterUnsubscribed: '已退订',
    starred: '收藏',
    allCreators: '全部创作者',
    pinnedHeading: (count) => `置顶 (${count})`,
    subscriptionsHeading: (count) => `订阅 (${count})`,
    settings: '设置(Settings)',
    downloads: '下载',
    search: '搜索',
    unpin: '取消置顶',
    pin: '置顶',
    delete: '删除',
    unsubscribedTag: '（已退订）',
    paidTag: '付费档位',
    deleteConfirmTitle: (name) => `删除「${name}」？`,
    deleteConfirmDesc: '将同时删除所有帖子和已下载图片，此操作不可撤销。',
    confirmDelete: '确认删除',
    statusScraping: '正在抓取 Patreon...',
    statusScrapeError: '抓取出错，正在尝试备份文件...',
    statusSaving: '正在保存到数据库...',
    statusSynced: (count) => `✓ 已同步 ${count} 位创作者！`,
    statusDbError: (msg) => `数据库保存出错：${msg}`,
    statusError: (msg) => `出错：${msg}`,
    syncBannerWarning: '正在同步订阅列表，请勿关闭窗口…',
  },
  postList: {
    starredHeading: (count) => `收藏 (${count})`,
    modeNormalBare: '普通',
    modeFullBare: '完整',
    syncingLabel: (modeLabel, progress, total) => `⟳ ${modeLabel}同步 ${progress}/${total}`,
    syncingPostsLabel: '正在同步帖子…',
    downloadingImagesLabel: '正在下载图片…',
    pause: '⏸ 暂停',
    cancel: '✕ 取消',
    downloadingImages: (progress, total) => `🖼 下载图片 ${progress}/${total}`,
    maxPostsTooltip: '本次抓取的帖子数量上限',
    onlyNewPosts: '仅新帖',
    onlyNewPostsTooltip: '遇到已同步过的帖子就提前停止翻页，只拉取新增内容',
    modeNormal: '↓ 普通',
    modeFull: '⬇ 完整',
    modeNormalDesc: '内容+资产',
    modeFullDesc: '普通+自动下载',
    resume: (done) => `↻ 继续 ${done}/...`,
    resync: '↓ 重新',
    resumeDownload: (done, total) => `↻ 继续下载 ${done}/${total}`,
    assets: 'Assets',
    failedCount: (n) => `⚠ ${n} 张失败`,
    clearDataTooltip: '清除该创作者的所有已同步数据',
    searchPlaceholder: '搜索帖子...',
    filter: '筛选',
    noStarredPosts: '暂无收藏帖子',
    noPostsFound: '未找到帖子',
    selectCreator: '请选择创作者',
    starredEmptyHint: '在帖子列表或阅读页中点击 ★ 收藏帖子',
    notSyncedHint: '这位创作者还没有同步过帖子。',
    chooseCreatorHint: '从侧栏选择一位创作者以查看其帖子。',
    syncing: '同步中...',
    syncNow: '立即同步帖子',
    removeFromStarred: '取消收藏',
    addToStarred: '加入收藏',
    prev: '上一页',
    next: '下一页',
    jumpToPageTooltip: '跳转到指定页',
    clearDataTitle: (name) => `清除「${name ?? '该创作者'}」的已同步数据？`,
    clearDataDesc: (count) => `将永久删除全部 ${count} 篇帖子、附件和已下载图片。创作者仍会保留在库中，可随时重新同步。`,
    clearDataConfirm: '清除数据',
  },
  readingView: {
    noSelection: '未选择帖子',
    selectPostHint: '从列表中选择一篇帖子以查看正文和附件。',
    original: '原文',
    removeFromStarred: '取消收藏',
    addToStarred: '加入收藏',
    imagePostHint: '图片帖 — 请查看下方附件。',
    noTextContent: '该帖子没有正文内容。',
    savedToDownloads: '✓ 已保存到下载',
    audioHeading: (count) => `🎵 音频 (${count})`,
    videoHeading: (count) => `🎬 视频 (${count})`,
    openInSystem: '在系统中打开',
    saveToDownloads: '保存到 Downloads',
    notDownloaded: '未下载',
    attachmentsHeading: (count) => `📎 附件 (${count})`,
    save: '保存',
  },
  filterPanel: {
    free: '免费',
    presetAll: '全部',
    preset7d: '近7天',
    preset30d: '近30天',
    presetYear: '今年',
    presetCustom: '自定义',
    publishDate: '发布日期',
    from: '从',
    to: '到',
    paidTier: '付费档位',
    all: '全部',
  },
  imageGallery: {
    imagesHeading: (count) => `图片 (${count})`,
    small: '小',
    large: '大',
    saveToDownloads: '保存到下载',
  },
  thumbnails: {
    regenerateButton: '重新生成缩略图',
    backfillProgress: (done, total) => `正在生成缩略图…${done}/${total}`,
    backfillDone: '缩略图生成完成',
    backfillFailed: (failed) => `${failed} 张缩略图生成失败`,
  },
  lightbox: {
    zoomOut: '缩小 (-)',
    resetZoom: '重置缩放 (0)',
    zoomIn: '放大 (+)',
    restoreZoom: '还原 (0)',
    properties: '属性 (I)',
    publishedAt: (date) => `发布于 ${date}`,
    downloadedAt: (date) => `下载于 ${date}`,
    saveToDownloads: '保存到下载',
    close: '关闭 (Esc)',
    fullscreen: '全屏',
    exitFullscreen: '退出全屏 (Esc)',
  },
  comments: {
    heading: (n) => `评论 (${n})`,
    refresh: '刷新',
    backfillProgress: (done, total) => `正在抓取帖子评论 ${done}/${total} 篇`,
    loading: '加载评论中…',
    empty: '暂无评论',
    notLoaded: '点击刷新加载评论',
    error: '评论加载失败',
    unknownAuthor: '匿名',
    authorBadge: '作者',
    openProfile: '打开 Patreon 主页',
  },
  favorites: {
    title: '收藏',
    mediaTab: '媒体',
    postsTab: '帖子',
    countMedia: (n) => `${n} 张`,
    countPosts: (n) => `${n} 篇`,
    filterCreator: '按创作者筛选',
    allCreators: '全部创作者',
    sortBy: '排序方式',
    thumbnailSize: '缩略图大小',
    sortName: (k) => ({ favorited: '收藏时间', published: '发布日期', added: '下载日期', name: '文件名', size: '大小' }[k] ?? k),
    asc: '升序',
    desc: '降序',
    emptyMedia: '还没有收藏的图片 — 在媒体视图里点右上角星标',
    emptyPosts: '还没有收藏的帖子',
  },
  perfHud: {
    title: 'PERF',
    fps: 'FPS',
    frame: '帧时',
    heap: 'JS 内存',
    pressure: '渲染压力',
    processSection: '本进程 · 主进程+子进程',
    rss: 'RSS 内存',
    cpu: 'CPU',
    collapse: '折叠',
    expand: '展开',
    close: '关闭',
    settingLabel: '性能悬浮窗',
  },
  downloads: {
    backToLibrary: '返回书库',
    heading: '下载',
    countDownloading: (n) => `${n} 个下载中`,
    countQueued: (n) => `${n} 个排队中`,
    countFailed: (n) => `${n} 个失败`,
    countPaused: (n) => `${n} 个已暂停`,
    pauseAll: '全部暂停',
    resumeAll: '全部继续',
    retryAllFailed: '重试全部失败项',
    cancelAll: '全部取消',
    retry: '重试',
    remove: '移除',
    sectionDownloading: '下载中',
    sectionQueued: '排队中',
    sectionFailed: '失败',
    sectionPaused: '已暂停',
    pausedLabel: '已暂停',
    sectionCompleted: '已完成',
    clearCompleted: '清除已完成',
    empty: '还没有下载任务。先到创作者的帖子页发起图片下载。',
    network: '网络',
    diskWrite: '磁盘写入',
    window: '最近 60 秒',
    stalled: (secs) => `已 ${secs} 秒没有数据`,
    collapseMonitor: '收起吞吐图',
    expandMonitor: '展开吞吐图',
    etaLeft: (t) => `剩余 ${t}`,
    moreQueued: (n) => `还有 ${n} 个排队中…`,
    queuedDash: '—',
    errorNetwork: '下载失败',
    errorRegistrationFailed: '文件已保存，登记失败',
    errorRegistrationMissing: '文件已保存，但资料记录已不存在',
    errorFileMissing: '已保存的文件不存在，需要重新下载',
    retryReRegisterHint: '重试只会重新登记，不会重新下载',
    actionError: '操作失败',
    dismissError: '关闭提示',
    retryPartial: (recovered, failed) => `已恢复 ${recovered} 项，仍有 ${failed} 项未恢复`,
    recordedFailures: (n) => `资料库中还有 ${n} 项上次运行的失败记录`,
  },
  mediaView: {
    postsTab: '帖子',
    mediaTab: '媒体',
    count: (n) => `${n} 张`,
    newestFirst: '最新在前',
    oldestFirst: '最早在前',
    jumpToMonth: '跳到月份',
    wheelDone: '完成',
    favorite: '收藏',
    unfavorite: '取消收藏',
    kindName: (k) => ({ all: '全部', image: '图片', video: '视频', audio: '音频' }[k] ?? k),
    scrollToTop: '回到顶端',
    scrollToBottom: '跳到底端',
    loading: '加载中…',
    empty: '暂无已下载的图片。先在帖子页同步/下载图片后再来这里查看。',
    select: '选择',
    cancel: '取消',
    selectedCount: (n) => `已选 ${n} 张`,
    deleteSelected: '删除',
    deleteConfirmTitle: (n) => `删除 ${n} 张图片?`,
    deleteConfirmDesc: '将把所选文件移入废纸篓。移入失败的文件会保留在原处。',
    deletePermanent: '将永久删除所选文件，无法从废纸篓恢复。',
    deleteFailed: '未能完成删除。请检查文件、删除设置和资料库状态。',
    deletePartial: (n, f, d, t) => `已清理 ${n} 项。文件操作失败 ${f} 项，资料库记录异常 ${d} 项，缩略图清理失败 ${t} 项。`,
  },
  selfCheck: {
    heading: '运行自检',
    description: '检查本机环境是否正常（目录、数据库、代理、网络连通性）。不会登录或修改你的数据。',
    run: '运行自检',
    running: '检查中…',
    copy: '复制结果',
    copied: '已复制',
    checks: {
      data_dir: '应用数据目录',
      images_dir: '图片目录',
      downloads_dir: '下载目录',
      database: '数据库读写',
      proxy: '代理解析',
      system_info: '系统信息',
      patreon_connectivity: 'Patreon 连通性',
    },
  },
  backup: {
    title: "备份与恢复",
    intro: "整库备份包含帖子、评论、收藏、同步历史、偏好和原始媒体。请妥善保管整个文件夹，内容未加密。",
    privacy: "不含账号、登录凭据、代理、缩略图、下载临时文件或临时下载链接。恢复后如需下载，请重新登录并手动同步。",
    backup: "创建备份",
    restore: "恢复整库",
    rollback: "回到恢复前的资料",
    chooseBackup: "选择备份文件夹",
    chooseTarget: "选择备份位置",
    chooseEmpty: "选择空文件夹存放新媒体",
    preferences: "恢复使用偏好",
    preview: "检查并预览",
    confirm: "确认并准备切换",
    restart: "立即重启并切换",
    restartHint: "校验完成。请重启一次以打开所选资料库。",
    warning: "整库切换会保留当前资料供回退。两边的内容不会合并。完成后需重启一次，联网任务需手动开始。",
    source: "来源",
    target: "目标",
    space: "预计需要 / 可用",
    local: "本机数据库空间",
    insufficient: "可用空间不足",
    missing: "原件缺失",
    unregistered: "未登记的原文件",
    complete: "备份完成",
    partial: "备份已保存，部分原件缺失",
    readonly: "正在备份，可继续只读浏览",
    prepare: "等待同步、评论和下载安全暂停",
    inventory: "核对资料和可用空间",
    records: "处理数据库和偏好",
    verify: "校验文件",
    copy: "复制原文件",
    finish: "正在完成",
    cancelled: "操作已取消",
    cancelling: "正在安全停止",
    close: "关闭",
    switched: "已切换资料库。可离线浏览，联网任务需手动开始。",
    error: "操作提示",
    created: "保存时间",
    partialHint: "这些文件在备份时已经缺失，恢复后会显示为未下载。",
    counts: "创作者、帖子、标签、评论、附件、同步记录、原文件",
  },
  reading: {
    heading: "阅读与隐私",
    history: "阅读历史",
    all: "全部",
    pending: "待阅",
    unread: "未读",
    reading: "在读",
    read: "已读",
    markRead: "标为已读",
    markUnread: "标为未读",
    markAll: "全部标为已读",
    resetAll: "全部标为未读",
    bulkRead: "将此创作者的所有帖子标为已读？不会新增历史记录。",
    bulkUnread: "将此创作者的所有帖子标为未读并重置续读位置？访问历史会保留。",
    resume: "继续阅读",
    restart: "从头开始",
    noImage: "上次的图片暂不可用，可从头阅读。",
    search: "搜索标题或创作者",
    empty: "没有符合条件的帖子",
    forget: "删除此记录和续读位置",
    clear: "清空阅读历史",
    confirmClear: "清空整个资料库的阅读历史和续读位置？已读标记、收藏和原文件会保留。",
    confirm: "确认",
    private: "无痕阅读",
    privateHint: "暂停自动标记、历史和进度记录。手动标记仍会生效。",
    auto: "自动标记已读",
    autoHint: "在前台停留足够时间并读到正文或图集末尾后标记。",
    delay: "有效停留时间",
    delayHint: "仅在阅读窗口处于前台时计时。快速翻过的帖子不记入历史。",
    save: "保存续读位置",
    saveHint: "记住正文进度和图片位置。关闭后停止更新，已有记录可在阅读历史中清空。",
    record: "记录阅读历史",
    recordHint: "在本机为每篇帖子保留最近一次访问。续读位置可单独设置。",
    keep: "历史与进度保留时间",
    keepHint: "到期后清除历史和进度，保留已读标记。缩短期限会清理过期记录。",
    forever: "永久保留",
    backup: "整库备份包含阅读历史和续读位置",
    backupHint: "默认关闭。开启后阅读记录将随未加密的备份保存。已读标记始终随帖子保存。",
    excluded: "阅读历史与续读位置已排除。已读标记随帖子保存。",
    included: "本次备份会包含阅读历史和续读位置。可在「阅读与隐私」中关闭。",
    failed: "无法更新阅读记录，请重试。",
    loadError: "读取阅读记录失败",
    settingsError: "无法保存设置，请重试。",
    demo: "演示模式不记录真实阅读历史",
    filter: "按阅读状态筛选",
    anyCreator: "所有创作者",
    remove: "移除",
    emptyHistory: "还没有阅读记录。停留达到设定时间后会自动记录。",
    more: "加载更多",
    fromImage: "继续查看图片",
    disabled: "无痕阅读已开启，不会自动记录本次阅读。",
    disabledHistory: "阅读历史已暂停记录。",
    seconds: n => n + " 秒",
    days: n => n + " 天",
  },
  settingsNav: {
    account: '账号',
    sync: '同步偏好',
    network: '网络 / 代理',
    storage: '存储',
    migration: '迁移记录',
    appearance: '外观',
    language: '语言(Language)',
    about: '关于',
    developer: '开发者模式',
    history: '同步历史',
    backToLibrary: '返回库',
  },
  migrationHistory: {
    heading: '迁移记录',
    desc: '每次图片目录迁移的开始时间、源/目标路径、文件数与字节数、校验方式与最终状态。失败项可展开查看错误详情。',
    empty: '还没有迁移记录。更改图片目录或恢复默认时，迁移会记录在这里。',
    clearButton: '清空历史',
    statusRunning: '进行中',
    statusSuccess: '成功',
    statusFailed: '失败',
    statusRolledBack: '已回滚',
    restoreDefault: '恢复默认目录',
    toCustom: '迁移至自定义目录',
    files: (n) => `${n} 个文件`,
  },
  settingsHistory: {
    heading: '同步历史',
    desc: '每次同步的运行记录。数据可随时清空，不影响已抓取的帖子。',
    empty: '还没有同步记录。',
    clearButton: '清空历史',
    rebuildIndexLabel: '搜索索引',
    rebuildIndexDesc: '重建全局搜索索引（仅索引，帖子数据不受影响）。',
    rebuildButton: '重建索引',
    rebuildDone: '已重建',
    subscriptionsTarget: '全部订阅',
    postsImported: (n) => `+${n} 帖子`,
    creatorsScanned: (n) => `${n} 位创作者`,
    statusRunning: '进行中',
    statusSuccess: '成功',
    statusFailed: '失败',
    statusCancelled: '已取消',
    statusInterrupted: '已中断',
  },
  search: {
    placeholder: '搜索所有帖子…',
    heading: '搜索',
    empty: '输入关键词，搜索所有创作者的帖子标题和正文。',
    noResults: (q) => `没有匹配「${q}」的帖子。`,
    resultsCount: (n) => `${n} 条结果`,
  },
  workbench: {
    flipHint: '← → 翻页',
    zen: '专注阅读',
    zenExit: '返回',
    syncPosts: '同步',
    downloadAssets: '下载',
    noPosts: '还没有帖子——点「同步」抓取。',
  },
  timeline: {
    heading: '全部动态',
    empty: '还没有帖子。',
    pick: '从左侧选择一条帖子阅读。',
    openInWorkbench: '在工作台打开',
  },
  commandPalette: {
    placeholder: '跳转创作者、搜索帖子、执行命令…',
    groupCreators: '创作者',
    groupPosts: '帖子',
    groupCommands: '命令',
    empty: '没有匹配项',
    cmdSyncAll: '同步所有订阅',
    cmdDownloads: '打开下载',
    cmdSettings: '打开设置',
    cmdBackfillComments: '抓取当前作者的全部评论',
    cmdBackfillCommentsAll: '抓取所有帖子的评论（缺失的）',
    cmdSearch: '打开搜索',
  },
  settingsAccount: {
    heading: '账号',
    creator: '创作者',
    patron: '赞助人',
    logout: '登出',
    notLoggedIn: '未登录',
    connectHint: '连接你的 Patreon 账号以同步订阅列表',
    loginButton: '登录 Patreon',
    followedHeading: (total, paid) => `关注的创作者 (${total} 位，其中 ${paid} 位付费)`,
    lastSynced: (date) => `上次同步：${date}`,
    demoModeHidden: '演示模式已开启，账号信息已隐藏。',
  },
  settingsAppearance: {
    heading: '外观',
    themeLabel: '主题',
    themeDesc: '控制整个应用的配色方案',
    dark: '深色',
    light: '浅色',
    system: '跟随系统',
    panelWidthLabel: '面板宽度',
    panelWidthValue: (sidebar, postList) => `侧栏 ${sidebar}px · 帖子列表 ${postList}px`,
    restoreDefault: '恢复默认宽度',
    layoutLabel: '布局',
    layoutDesc: '经典三栏,或工作台(侧边导航栏 + 阅读画布 + 底部作品胶片条)。',
    layoutClassic: '经典三栏',
    layoutWorkbench: '工作台',
    colorThemeLabel: '配色主题',
    colorThemeDesc: '为整个应用换一套配色。暗夜狼已可用;其余角色主题仍在打磨,收在开发者模式里。',
    themeName: (ct) => (({ 'default': '默认', 'reading-room': '阅读室', 'dhole': '豺 Dhole', 'nightwolf': '暗夜狼', 'azure-fox': '蓝狐' } as Record<string, string>)[ct] ?? ct),
  },
  settingsNetwork: {
    heading: '网络 / 代理',
    proxyModeLabel: '代理模式',
    proxyModeDesc: '自动 = 读取 macOS 系统代理（scutil）；手动 = 使用下方地址；关闭 = 不走代理',
    auto: '自动',
    manual: '手动',
    off: '关闭',
    manualAddrLabel: '手动代理地址',
    manualAddrFormat: '格式：http://host:port，例如 http://127.0.0.1:7890',
  },
  settingsStorage: {
    heading: '存储',
    dataDirLabel: '数据目录',
    openInFinder: '在 Finder 中打开',
    storageUsedLabel: '占用空间',
    deleteModeLabel: '删除方式',
    deleteModeDesc: '在 Media 页删除图片时:移入废纸篓(可恢复),或直接永久删除。',
    deleteModeTrash: '移入废纸篓',
    deleteModeDirect: '直接删除',
    database: (size) => `数据库 ${size}`,
    images: (size) => `图片 ${size}`,
    total: (size) => `合计 ${size}`,
    calculating: '计算中…',
    clearAllLabel: '清除全部数据',
    clearAllDesc: '删除所有帖子和图片。创作者订阅记录保留，可随时重新同步。',
    clearButton: '清除…',
    clearDialogTitle: '清除全部帖子和图片？',
    clearDialogDesc: '所有创作者的帖子、附件和下载图片将被永久删除。创作者订阅列表保留。',
    cancel: '取消',
    clearAll: '清除全部',
    imagesDirLabel: '图片存储位置',
    imagesDirDefault: '默认位置',
    changeFolderButton: '更改文件夹…',
    restoreDefaultButton: '恢复默认位置',
    migrationCopying: '正在复制文件…',
    migrationVerifying: '正在校验文件…',
    migrationDone: '迁移完成',
    migrationFailed: (msg) => `迁移失败：${msg}`,
    migrationPendingDownloads: '请先完成或取消下载队列中的任务，包括已暂停的任务，然后重试迁移。',
    verifyModeLabel: '校验模式',
    verifyModeSize: '大小对比',
    verifyModeHash: '完整 Hash 校验',
    lastMigrationLabel: '最近一次迁移',
    migrationFilesUnit: '个文件',
    viewAllMigrations: '查看全部迁移记录',
  },
  settingsSync: {
    heading: '同步偏好',
    maxPostsLabel: '默认最大帖子数',
    maxPostsDesc: '每次同步拉取的上限，下次打开 app 时生效',
    defaultModeLabel: '默认同步模式',
    defaultModeDesc: '普通 = 内容 + 资产；完整 = 普通 + 自动下载图片',
    modeNormal: '↓ 普通',
    modeFull: '⬇ 完整',
    timeoutLabel: '图片下载超时（秒）',
    timeoutDesc: '单张图片下载的最大等待时间，修改后下次启动 app 生效',
    concurrencyLabel: '同时下载数',
    concurrencyDesc: '同时下载的文件数（1–10）。调高更快，但更容易被 Patreon 限流导致失败。立即生效',
    commentConcurrencyLabel: '评论抓取并发数',
    commentConcurrencyDesc: '批量抓取评论时同时处理的帖子数（1–10）。调高更快，但更容易触发 Patreon 限流；每个并发仍保留帖间 350ms 停顿。下次抓取生效',
    retriesLabel: '失败重试次数',
    retriesDesc: '网络等临时性失败的自动重试次数。链接失效等永久性失败不会重试',
    delayLabel: '图片下载延迟',
    delayDesc: '每张图片下载后的等待时间，减少触发 CDN 限流的风险（50–5000 ms）',
    msUnit: 'ms',
    jitterLabel: '随机抖动',
    jitterDesc: '在延迟基础上叠加 0 到此值的随机时间，避免请求间隔过于规律（50–2000 ms）',
    msCapUnit: 'ms 上限',
    assetDownloadHeading: '资产下载',
    assetDownloadDesc: '点击 "Assets" 时下载哪几类资产',
    imagesLabel: '🖼 图片',
    imagesDesc: 'post 内嵌图片、封面图',
    audioLabel: '🎵 音频',
    audioDesc: 'MP3、M4A、WAV 等音频文件',
    attachmentsLabel: '📎 附件',
    attachmentsDesc: 'PDF、ZIP、PSD 等可下载文件',
  },
  settingsAbout: {
    heading: '关于',
    appVersion: '应用版本',
    database: '数据库',
    debugMode: '开发者模式',
    debugOutputLabel: '调试输出',
    debugModeTerminal: '独立终端',
    debugModeInherit: '当前终端',
    debugModeNone: '无输出',
    demoMode: '演示模式',
    sampleNotifications: '示例通知',
    sampleNotificationsButton: '触发',
  },
  settingsLanguage: {
    heading: '语言',
    description: '切换应用的界面语言',
    chinese: '中文',
    english: 'English',
  },
  notifications: {
    title: '通知',
    open: '通知',
    empty: '暂无通知',
    emptyHint: '同步、下载和抓取过程中的问题会出现在这里',
    markAllRead: '全部已读',
    clearAll: '清空',
    dismiss: '移除',
    close: '关闭',
    repeat: (count: number) => `×${count}`,
    justNow: '刚刚',
    minutesAgo: (n: number) => `${n} 分钟前`,
    hoursAgo: (n: number) => `${n} 小时前`,
    daysAgo: (n: number) => `${n} 天前`,
    actionOpenDownloads: '打开下载页',
    actionOpenCreator: '打开创作者',
    actionOpenSettings: '打开设置',
    actionRetry: '重试',
    postSyncFailed: '帖子同步失败',
    postSyncPartial: (failed: number) => `${failed} 个帖子同步失败`,
    postSyncDone: (count: number) => `同步完成 · ${count} 个帖子`,
    imageDownloadFailed: '图片下载失败',
    imageDownloadPartial: (failed: number) => `${failed} 张图片下载失败`,
    imageDownloadDone: (count: number) => `下载完成 · ${count} 个文件`,
    commentFetchFailed: '评论抓取失败',
    commentFetchPartial: (failed: number) => `${failed} 个帖子的评论抓取失败`,
    commentFetchDone: (count: number) => `评论抓取完成 · ${count} 个帖子`,
    subscriptionSyncFailed: '订阅同步失败',
  },
};

const en: Translations = {
  common: {
    cancel: 'Cancel',
    unknownDate: 'Unknown Date',
  },
  sidebar: {
    syncSubscriptionsTooltip: 'Sync Subscriptions',
    searchPlaceholder: 'Search creators...',
    filterAll: 'All',
    filterFree: 'Free',
    filterPaid: 'Paid',
    filterUnsubscribed: "Unsub'd",
    starred: 'Starred',
    allCreators: 'All Creators',
    pinnedHeading: (count) => `Pinned (${count})`,
    subscriptionsHeading: (count) => `Subscriptions (${count})`,
    settings: 'Settings',
    downloads: 'Downloads',
    search: 'Search',
    unpin: 'Unpin',
    pin: 'Pin',
    delete: 'Delete',
    unsubscribedTag: '(Unsubscribed)',
    paidTag: 'Paid Tier',
    deleteConfirmTitle: (name) => `Delete "${name}"?`,
    deleteConfirmDesc: 'This will also delete all posts and downloaded images. This action cannot be undone.',
    confirmDelete: 'Confirm Delete',
    statusScraping: 'Scraping Patreon...',
    statusScrapeError: 'Scrape error, trying backup file...',
    statusSaving: 'Saving to database...',
    statusSynced: (count) => `✓ ${count} creators synced!`,
    statusDbError: (msg) => `DB save error: ${msg}`,
    statusError: (msg) => `Error: ${msg}`,
    syncBannerWarning: "Syncing subscriptions — please don't close this window…",
  },
  postList: {
    starredHeading: (count) => `Starred (${count})`,
    modeNormalBare: 'Normal',
    modeFullBare: 'Full',
    syncingLabel: (modeLabel, progress, total) => `⟳ Syncing (${modeLabel}) ${progress}/${total}`,
    syncingPostsLabel: 'Syncing posts…',
    downloadingImagesLabel: 'Downloading images…',
    pause: '⏸ Pause',
    cancel: '✕ Cancel',
    downloadingImages: (progress, total) => `🖼 Downloading images ${progress}/${total}`,
    maxPostsTooltip: 'Max posts to scrape',
    onlyNewPosts: 'New posts only',
    onlyNewPostsTooltip: 'Stop paging as soon as an already-synced post is found — only pulls new content',
    modeNormal: '↓ Normal',
    modeFull: '⬇ Full',
    modeNormalDesc: 'Content + assets',
    modeFullDesc: 'Normal + auto-download',
    resume: (done) => `↻ Resume ${done}/...`,
    resync: '↓ Resync',
    resumeDownload: (done, total) => `↻ Resume download ${done}/${total}`,
    assets: 'Assets',
    failedCount: (n) => `⚠ ${n} failed`,
    clearDataTooltip: 'Clear all synced data for this creator',
    searchPlaceholder: 'Search posts...',
    filter: 'Filter',
    noStarredPosts: 'No starred posts',
    noPostsFound: 'No posts found',
    selectCreator: 'Select a creator',
    starredEmptyHint: 'Click ★ on a post row or the reading view to star it',
    notSyncedHint: "We haven't synced any posts for this creator yet.",
    chooseCreatorHint: 'Choose a creator from the sidebar to view their posts.',
    syncing: 'Syncing...',
    syncNow: 'Sync Posts Now',
    removeFromStarred: 'Remove from starred',
    addToStarred: 'Add to starred',
    prev: 'Prev',
    next: 'Next',
    jumpToPageTooltip: 'Jump to page',
    clearDataTitle: (name) => `Clear synced data for ${name ?? 'this creator'}?`,
    clearDataDesc: (count) => `This will permanently delete all ${count} posts, attachments, and downloaded images. The creator will remain in your library and can be re-synced at any time.`,
    clearDataConfirm: 'Clear Data',
  },
  readingView: {
    noSelection: 'No Selection',
    selectPostHint: 'Select a post from the list to view its contents and attachments.',
    original: 'Original',
    removeFromStarred: 'Remove from starred',
    addToStarred: 'Add to starred',
    imagePostHint: 'Image post — see attachments below.',
    noTextContent: 'No text content available for this post.',
    savedToDownloads: '✓ Saved to Downloads',
    audioHeading: (count) => `🎵 Audio (${count})`,
    videoHeading: (count) => `🎬 Video (${count})`,
    openInSystem: 'Open in system',
    saveToDownloads: 'Save to Downloads',
    notDownloaded: 'Not downloaded',
    attachmentsHeading: (count) => `📎 Attachments (${count})`,
    save: 'Save',
  },
  filterPanel: {
    free: 'Free',
    presetAll: 'All',
    preset7d: 'Last 7 days',
    preset30d: 'Last 30 days',
    presetYear: 'This year',
    presetCustom: 'Custom',
    publishDate: 'Publish Date',
    from: 'From',
    to: 'To',
    paidTier: 'Paid Tier',
    all: 'All',
  },
  imageGallery: {
    imagesHeading: (count) => `Images (${count})`,
    small: 'Small',
    large: 'Large',
    saveToDownloads: 'Save to Downloads',
  },
  thumbnails: {
    regenerateButton: 'Regenerate thumbnails',
    backfillProgress: (done, total) => `Generating thumbnails…${done}/${total}`,
    backfillDone: 'Thumbnail generation complete',
    backfillFailed: (failed) => `${failed} thumbnail${failed === 1 ? '' : 's'} failed to generate`,
  },
  lightbox: {
    zoomOut: 'Zoom Out (-)',
    resetZoom: 'Reset Zoom (0)',
    zoomIn: 'Zoom In (+)',
    restoreZoom: 'Restore (0)',
    properties: 'Properties (I)',
    publishedAt: (date) => `Published at ${date}`,
    downloadedAt: (date) => `Downloaded at ${date}`,
    saveToDownloads: 'Save to Downloads',
    close: 'Close (Esc)',
    fullscreen: 'Fullscreen',
    exitFullscreen: 'Exit fullscreen (Esc)',
  },
  comments: {
    heading: (n) => `Comments (${n})`,
    refresh: 'Refresh',
    backfillProgress: (done, total) => `Fetching comments for posts ${done}/${total}`,
    loading: 'Loading comments…',
    empty: 'No comments yet',
    notLoaded: 'Click Refresh to load comments',
    error: 'Failed to load comments',
    unknownAuthor: 'Anonymous',
    authorBadge: 'Author',
    openProfile: 'Open Patreon profile',
  },
  favorites: {
    title: 'Favorites',
    mediaTab: 'Media',
    postsTab: 'Posts',
    countMedia: (n) => `${n} images`,
    countPosts: (n) => `${n} posts`,
    filterCreator: 'Filter by creator',
    allCreators: 'All creators',
    sortBy: 'Sort by',
    thumbnailSize: 'Thumbnail size',
    sortName: (k) => ({ favorited: 'Favorited', published: 'Published', added: 'Downloaded', name: 'Name', size: 'Size' }[k] ?? k),
    asc: 'Ascending',
    desc: 'Descending',
    emptyMedia: 'No favorited images yet — star one from the Media view',
    emptyPosts: 'No starred posts yet',
  },
  perfHud: {
    title: 'PERF',
    fps: 'FPS',
    frame: 'Frame',
    heap: 'JS Heap',
    pressure: 'Pressure',
    processSection: 'This process · main + children',
    rss: 'RSS',
    cpu: 'CPU',
    collapse: 'Collapse',
    expand: 'Expand',
    close: 'Close',
    settingLabel: 'Performance HUD',
  },
  downloads: {
    backToLibrary: 'Back to Library',
    heading: 'Downloads',
    countDownloading: (n) => `${n} downloading`,
    countQueued: (n) => `${n} queued`,
    countFailed: (n) => `${n} failed`,
    countPaused: (n) => `${n} paused`,
    pauseAll: 'Pause all',
    resumeAll: 'Resume all',
    retryAllFailed: 'Retry all failed',
    cancelAll: 'Cancel all',
    retry: 'Retry',
    remove: 'Remove',
    sectionDownloading: 'Downloading',
    sectionQueued: 'Queued',
    sectionFailed: 'Failed',
    sectionPaused: 'Paused',
    pausedLabel: 'Paused',
    sectionCompleted: 'Completed',
    clearCompleted: 'Clear completed',
    empty: "No downloads yet. Start an image download from a creator's Posts view.",
    network: 'Network',
    diskWrite: 'Disk write',
    window: 'last 60s',
    stalled: (secs) => `No bytes for ${secs}s`,
    collapseMonitor: 'Collapse throughput chart',
    expandMonitor: 'Show throughput chart',
    etaLeft: (t) => `${t} left`,
    moreQueued: (n) => `+${n} more queued…`,
    queuedDash: '—',
    errorNetwork: 'Download failed',
    errorRegistrationFailed: 'File saved, library registration failed',
    errorRegistrationMissing: 'File saved, but the library record no longer exists',
    errorFileMissing: 'The saved file is missing — download it again',
    retryReRegisterHint: 'Retry only re-registers this file; it will not download again',
    actionError: 'Action failed',
    dismissError: 'Dismiss',
    retryPartial: (recovered, failed) => `${recovered} recovered, ${failed} still failing`,
    recordedFailures: (n) => `${n} failure${n === 1 ? '' : 's'} recorded by a previous run`,
  },
  mediaView: {
    postsTab: 'Posts',
    mediaTab: 'Media',
    count: (n) => `${n} image${n === 1 ? '' : 's'}`,
    newestFirst: 'Newest',
    oldestFirst: 'Oldest',
    jumpToMonth: 'Jump to month',
    wheelDone: 'Done',
    favorite: 'Favorite',
    unfavorite: 'Remove from favorites',
    kindName: (k) => ({ all: 'All', image: 'Images', video: 'Video', audio: 'Audio' }[k] ?? k),
    scrollToTop: 'Back to top',
    scrollToBottom: 'Jump to bottom',
    loading: 'Loading…',
    empty: 'No downloaded images yet. Sync/download images from the Posts view first.',
    select: 'Select',
    cancel: 'Cancel',
    selectedCount: (n) => `${n} selected`,
    deleteSelected: 'Delete',
    deleteConfirmTitle: (n) => `Delete ${n} image${n === 1 ? '' : 's'}?`,
    deleteConfirmDesc: 'Move the selected files to Trash. Files that cannot be moved will be kept in place.',
    deletePermanent: 'Permanently delete the selected files. They cannot be recovered from Trash.',
    deleteFailed: 'Deletion did not finish. Check the files, delete mode and library status.',
    deletePartial: (n, f, d, t) => `Cleared ${n}. File operations failed for ${f}, library records failed for ${d}, and thumbnail cleanup failed for ${t}.`,
  },
  selfCheck: {
    heading: 'Self-Check',
    description: 'Verify this machine\'s environment (folders, database, proxy, connectivity). Never logs in or modifies your data.',
    run: 'Run self-check',
    running: 'Checking…',
    copy: 'Copy results',
    copied: 'Copied',
    checks: {
      data_dir: 'App data folder',
      images_dir: 'Images folder',
      downloads_dir: 'Downloads folder',
      database: 'Database read/write',
      proxy: 'Proxy resolution',
      system_info: 'System info',
      patreon_connectivity: 'Patreon connectivity',
    },
  },
  backup: {
    title: "Backup and restore",
    intro: "Each unencrypted folder contains posts, comments, favourites, sync history, preferences and original media. Store the whole folder securely.",
    privacy: "Accounts, credentials, proxy settings, thumbnails, partial files and temporary download links are excluded. Sign in and sync manually before downloading again.",
    backup: "Create backup",
    restore: "Restore library",
    rollback: "Return to previous library",
    chooseBackup: "Choose backup folder",
    chooseTarget: "Choose backup location",
    chooseEmpty: "Choose empty folder for new media",
    preferences: "Restore preferences",
    preview: "Check and preview",
    confirm: "Confirm and prepare switch",
    restart: "Restart and switch now",
    restartHint: "Verified. Restart once to open the selected library.",
    warning: "Your current library stays available for rollback. Changes are never merged. Restart once to switch, then start online tasks manually.",
    source: "Source",
    target: "Destination",
    space: "Estimated / available",
    local: "Local database space",
    insufficient: "Insufficient space",
    missing: "Missing originals",
    unregistered: "Unregistered originals",
    complete: "Backup complete",
    partial: "Backup saved with missing originals",
    readonly: "Backup in progress. Browsing is read-only.",
    prepare: "Waiting for sync, comments and downloads to pause",
    inventory: "Checking inventory and free space",
    records: "Processing records and preferences",
    verify: "Verifying files",
    copy: "Copying originals",
    finish: "Finishing",
    cancelled: "Operation cancelled",
    cancelling: "Stopping safely",
    close: "Dismiss",
    switched: "Library switched. Browse offline and start online tasks manually.",
    error: "Transfer details",
    created: "Saved",
    partialHint: "These originals were missing at backup time and will appear as undownloaded.",
    counts: "Creators, posts, tags, comments, assets, sync runs, originals",
  },
  reading: {
    heading: "Reading and privacy",
    history: "Reading history",
    all: "All",
    pending: "To read",
    unread: "Unread",
    reading: "In progress",
    read: "Read",
    markRead: "Mark as read",
    markUnread: "Mark as unread",
    markAll: "Mark all as read",
    resetAll: "Mark all as unread",
    bulkRead: "Mark all posts by this creator as read? This adds no visits.",
    bulkUnread: "Mark all posts by this creator as unread and reset their positions? Visits will remain.",
    resume: "Continue reading",
    restart: "Start over",
    noImage: "The previous image is unavailable. You can start over.",
    search: "Search posts or creators",
    empty: "No matching posts",
    forget: "Remove visit and position",
    clear: "Clear reading history",
    confirmClear: "Clear all visits and positions across the library? Read marks, favourites and files will stay.",
    confirm: "Confirm",
    private: "Private reading",
    privateHint: "Pause automatic marks, history and position updates. Manual changes still apply.",
    auto: "Mark as read automatically",
    autoHint: "Mark a post after the viewing delay and reaching the end of the text or gallery.",
    delay: "Viewing delay",
    delayHint: "Only time in the active window counts. Quick previews leave no history.",
    save: "Save reading positions",
    saveHint: "Remember text and image positions. Turning this off stops updates. Clear existing positions in Reading history.",
    record: "Record reading history",
    recordHint: "Keep the latest visit per post on this device. Positions are saved separately.",
    keep: "Keep visits and positions for",
    keepHint: "Expired visits and positions are removed. Shortening the period removes older entries. Read marks stay.",
    forever: "Forever",
    backup: "Include visits and positions in library backups",
    backupHint: "Off by default. Enabling this saves activity in unencrypted backups. Read marks always stay with posts.",
    excluded: "Visits and positions are excluded. Read marks are saved with posts.",
    included: "Visits and positions will be included. Change this in Reading and privacy.",
    failed: "Could not update reading activity. Please try again.",
    loadError: "Could not load reading activity",
    settingsError: "Could not save settings. Please try again.",
    demo: "Reading history is unavailable in Demo Mode",
    filter: "Filter by reading status",
    anyCreator: "All creators",
    remove: "Remove",
    emptyHistory: "No visits yet. Stay on a post for the viewing delay to record it.",
    more: "Load more",
    fromImage: "Resume at image",
    disabled: "Private reading is on. This visit will not be recorded automatically.",
    disabledHistory: "Recording new visits is off.",
    seconds: n => n + " seconds",
    days: n => n + " days",
  },
  settingsNav: {
    account: 'Account',
    sync: 'Sync',
    network: 'Network / Proxy',
    storage: 'Storage',
    migration: 'Migration Log',
    appearance: 'Appearance',
    language: 'Language',
    about: 'About',
    developer: 'Developer Mode',
    history: 'Sync History',
    backToLibrary: 'Back to Library',
  },
  migrationHistory: {
    heading: 'Migration Log',
    desc: 'Each image-directory migration: start time, source→target paths, file/byte counts, verify mode, and final status. Expand a failed entry for the error.',
    empty: 'No migrations yet. Changing the images folder or restoring the default will be recorded here.',
    clearButton: 'Clear history',
    statusRunning: 'Running',
    statusSuccess: 'Success',
    statusFailed: 'Failed',
    statusRolledBack: 'Rolled back',
    restoreDefault: 'Restore default directory',
    toCustom: 'Migrate to custom directory',
    files: (n) => `${n} files`,
  },
  settingsHistory: {
    heading: 'Sync History',
    desc: 'A log of each sync run. Safe to clear anytime — scraped posts are untouched.',
    empty: 'No sync runs yet.',
    clearButton: 'Clear history',
    rebuildIndexLabel: 'Search index',
    rebuildIndexDesc: 'Rebuild the global search index (index only — post data is untouched).',
    rebuildButton: 'Rebuild index',
    rebuildDone: 'Rebuilt',
    subscriptionsTarget: 'All subscriptions',
    postsImported: (n) => `+${n} posts`,
    creatorsScanned: (n) => `${n} creators`,
    statusRunning: 'Running',
    statusSuccess: 'Success',
    statusFailed: 'Failed',
    statusCancelled: 'Cancelled',
    statusInterrupted: 'Interrupted',
  },
  search: {
    placeholder: 'Search all posts…',
    heading: 'Search',
    empty: 'Type to search post titles and content across all creators.',
    noResults: (q) => `No posts match "${q}".`,
    resultsCount: (n) => `${n} results`,
  },
  workbench: {
    flipHint: '← → to flip',
    zen: 'Zen',
    zenExit: 'Back',
    syncPosts: 'Sync',
    downloadAssets: 'Download',
    noPosts: 'No posts yet — hit Sync to fetch them.',
  },
  timeline: {
    heading: 'All activity',
    empty: 'No posts yet.',
    pick: 'Pick an entry on the left to read.',
    openInWorkbench: 'Open in workbench',
  },
  commandPalette: {
    placeholder: 'Jump to a creator, search posts, run a command…',
    groupCreators: 'Creators',
    groupPosts: 'Posts',
    groupCommands: 'Commands',
    empty: 'No matches',
    cmdSyncAll: 'Sync all subscriptions',
    cmdDownloads: 'Open Downloads',
    cmdSettings: 'Open Settings',
    cmdBackfillComments: 'Fetch all comments for this creator',
    cmdBackfillCommentsAll: 'Fetch comments for all posts (missing only)',
    cmdSearch: 'Open Search',
  },
  settingsAccount: {
    heading: 'Account',
    creator: 'Creator',
    patron: 'Patron',
    logout: 'Log Out',
    notLoggedIn: 'Not logged in',
    connectHint: 'Connect your Patreon account to sync your subscriptions',
    loginButton: 'Log in to Patreon',
    followedHeading: (total, paid) => `Following (${total}, ${paid} paid)`,
    lastSynced: (date) => `Last synced: ${date}`,
    demoModeHidden: 'Demo Mode is on — account details are hidden.',
  },
  settingsAppearance: {
    heading: 'Appearance',
    themeLabel: 'Theme',
    themeDesc: "Controls the app's color scheme",
    dark: 'Dark',
    light: 'Light',
    system: 'System',
    panelWidthLabel: 'Panel Width',
    panelWidthValue: (sidebar, postList) => `Sidebar ${sidebar}px · Post list ${postList}px`,
    restoreDefault: 'Restore Default Width',
    layoutLabel: 'Layout',
    layoutDesc: 'Classic three panes, or Workbench (icon rail + reading canvas + a filmstrip dock of the creator’s posts).',
    layoutClassic: 'Classic 3-pane',
    layoutWorkbench: 'Workbench',
    colorThemeLabel: 'Color theme',
    colorThemeDesc: 'Recolor the whole app. Nightwolf is ready to use; the other character themes are still being polished and live under Developer Mode.',
    themeName: (ct) => (({ 'default': 'Default', 'reading-room': 'Reading Room', 'dhole': 'Dhole', 'nightwolf': 'Nightwolf', 'azure-fox': 'Azure Fox' } as Record<string, string>)[ct] ?? ct),
  },
  settingsNetwork: {
    heading: 'Network / Proxy',
    proxyModeLabel: 'Proxy Mode',
    proxyModeDesc: 'Auto = read the macOS system proxy (scutil); Manual = use the address below; Off = no proxy',
    auto: 'Auto',
    manual: 'Manual',
    off: 'Off',
    manualAddrLabel: 'Manual Proxy Address',
    manualAddrFormat: 'Format: http://host:port, e.g. http://127.0.0.1:7890',
  },
  settingsStorage: {
    heading: 'Storage',
    dataDirLabel: 'Data Directory',
    openInFinder: 'Open in Finder',
    storageUsedLabel: 'Storage Used',
    deleteModeLabel: 'Delete mode',
    deleteModeDesc: 'When deleting images in the Media view: move to Trash (recoverable), or delete permanently.',
    deleteModeTrash: 'Move to Trash',
    deleteModeDirect: 'Delete directly',
    database: (size) => `Database ${size}`,
    images: (size) => `Images ${size}`,
    total: (size) => `Total ${size}`,
    calculating: 'Calculating…',
    clearAllLabel: 'Clear All Data',
    clearAllDesc: 'Deletes all posts and images. Creator subscriptions are kept and can be re-synced anytime.',
    clearButton: 'Clear…',
    clearDialogTitle: 'Clear all posts and images?',
    clearDialogDesc: 'All posts, attachments, and downloaded images for every creator will be permanently deleted. Creator subscriptions are kept.',
    cancel: 'Cancel',
    clearAll: 'Clear All',
    imagesDirLabel: 'Images Storage Location',
    imagesDirDefault: 'Default location',
    changeFolderButton: 'Change Folder…',
    restoreDefaultButton: 'Restore Default Location',
    migrationCopying: 'Copying files…',
    migrationVerifying: 'Verifying files…',
    migrationDone: 'Migration complete',
    migrationFailed: (msg) => `Migration failed: ${msg}`,
    migrationPendingDownloads: 'Finish or cancel pending downloads, including paused jobs, before moving the library.',
    verifyModeLabel: 'Verification Mode',
    verifyModeSize: 'Size comparison',
    verifyModeHash: 'Full hash verification',
    lastMigrationLabel: 'Last migration',
    migrationFilesUnit: 'files',
    viewAllMigrations: 'View all migrations',
  },
  settingsSync: {
    heading: 'Sync Preferences',
    maxPostsLabel: 'Default Max Posts',
    maxPostsDesc: 'Upper limit fetched per sync, applied next time the app opens',
    defaultModeLabel: 'Default Sync Mode',
    defaultModeDesc: 'Normal = content + assets; Full = Normal + auto-download images',
    modeNormal: '↓ Normal',
    modeFull: '⬇ Full',
    timeoutLabel: 'Image Download Timeout (sec)',
    timeoutDesc: 'Max wait time per image download, applied next app launch',
    concurrencyLabel: 'Simultaneous downloads',
    concurrencyDesc: 'How many files download at once (1–10). Higher is faster but more likely to hit Patreon rate limits and fail. Takes effect immediately',
    commentConcurrencyLabel: 'Comment fetch concurrency',
    commentConcurrencyDesc: 'How many posts the bulk comment fetch works on at once (1–10). Higher is faster but more likely to hit Patreon rate limits; each worker still keeps the 350ms pause between posts. Applies to the next fetch',
    retriesLabel: 'Retries on failure',
    retriesDesc: 'Automatic retries for temporary failures like network errors. Permanent failures such as expired links are not retried',
    delayLabel: 'Image Download Delay',
    delayDesc: 'Wait time after each image download, reduces the risk of CDN rate-limiting (50–5000 ms)',
    msUnit: 'ms',
    jitterLabel: 'Random Jitter',
    jitterDesc: 'Adds 0 to this many extra ms on top of the delay, so requests are less evenly spaced (50–2000 ms)',
    msCapUnit: 'ms cap',
    assetDownloadHeading: 'Asset Downloads',
    assetDownloadDesc: 'Which asset types to download when clicking "Assets"',
    imagesLabel: '🖼 Images',
    imagesDesc: 'Inline post images, cover art',
    audioLabel: '🎵 Audio',
    audioDesc: 'MP3, M4A, WAV, and other audio files',
    attachmentsLabel: '📎 Attachments',
    attachmentsDesc: 'PDF, ZIP, PSD, and other downloadable files',
  },
  settingsAbout: {
    heading: 'About',
    appVersion: 'App Version',
    database: 'Database',
    debugMode: 'Developer Mode',
    debugOutputLabel: 'Debug Output',
    debugModeTerminal: 'Standalone Terminal',
    debugModeInherit: 'Current Terminal',
    debugModeNone: 'No Output',
    demoMode: 'Demo Mode',
    sampleNotifications: 'Sample notifications',
    sampleNotificationsButton: 'Emit',
  },
  settingsLanguage: {
    heading: 'Language',
    description: "Switch the app's display language",
    chinese: '中文',
    english: 'English',
  },
  notifications: {
    title: 'Notifications',
    open: 'Notifications',
    empty: 'No notifications',
    emptyHint: 'Problems during syncing, downloading, and scraping show up here',
    markAllRead: 'Mark all read',
    clearAll: 'Clear',
    dismiss: 'Remove',
    close: 'Close',
    repeat: (count: number) => `×${count}`,
    justNow: 'just now',
    minutesAgo: (n: number) => `${n}m ago`,
    hoursAgo: (n: number) => `${n}h ago`,
    daysAgo: (n: number) => `${n}d ago`,
    actionOpenDownloads: 'Open downloads',
    actionOpenCreator: 'Open creator',
    actionOpenSettings: 'Open settings',
    actionRetry: 'Retry',
    postSyncFailed: 'Post sync failed',
    postSyncPartial: (failed: number) =>
      `${failed} post${failed === 1 ? '' : 's'} failed to sync`,
    postSyncDone: (count: number) => `Sync complete · ${count} posts`,
    imageDownloadFailed: 'Image download failed',
    imageDownloadPartial: (failed: number) =>
      `${failed} image${failed === 1 ? '' : 's'} failed to download`,
    imageDownloadDone: (count: number) => `Download complete · ${count} files`,
    commentFetchFailed: 'Comment fetch failed',
    commentFetchPartial: (failed: number) =>
      `Comments failed for ${failed} post${failed === 1 ? '' : 's'}`,
    commentFetchDone: (count: number) => `Comments fetched · ${count} posts`,
    subscriptionSyncFailed: 'Subscription sync failed',
  },
};

export const translations: Record<Language, Translations> = { zh, en };

export function useTranslation(): Translations {
  const { settings } = useSettings();
  const lang: Language = settings.language ?? 'zh';
  return translations[lang];
}
