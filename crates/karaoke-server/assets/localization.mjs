import { WORDING } from "./wording.mjs";

const chinese = {
    "About": "关于",
    "About Karustoke": "关于 Karustoke",
    "Copy details": "复制详情",
    "Copied": "已复制",
    "Copying was blocked. Long-press the setup rows to copy them instead.": "无法复制。请长按设置信息手动复制。",
    "Setup": "设置信息",
    "Wording": "文字",
    "Your file needs a look": "你的文字文件需要检查",
    "From your file": "来自你的文件",
    "Download wording file": "下载文字文件",
    "Every line on the phones and TV, ready to edit. Karustoke reads {file} when it starts.": "手机和电视上的每一句文字，可直接修改。Karustoke 启动时会读取 {file}。",
    "Every line on the phones and TV, ready to edit. Set a song library or KARAOKE_WORDING_FILE so Karustoke can read it.": "手机和电视上的每一句文字，可直接修改。请设置歌曲库或 KARAOKE_WORDING_FILE，让 Karustoke 能读取它。",
    "\"{line}\" matches no line in this build, so it is skipped.": "“{line}”在这个版本中找不到对应的文字，已跳过。",
    "\"{line}\" uses a slot Karustoke doesn't fill, so it keeps its built-in text.": "“{line}”用了 Karustoke 不会填写的占位符，因此保留原有文字。",
    "Show build on screenshots": "在截图中显示版本",
    "A thin line at the top of every screen on this phone": "在这台手机的每个页面顶部显示一条细线",
    "Made with yt-dlp, FFmpeg, mpv and LRCLIB.": "使用 yt-dlp、FFmpeg、mpv 和 LRCLIB 制作。",
    "Instrumentals": "伴奏",
    "Downloader": "下载工具",
    "Title parser": "标题解析",
    "TV": "电视",
    "Singers": "演唱者",
    "In the queue": "队列中",
    "Idle": "空闲",
    "Loading a song": "正在载入歌曲",
    "Try again": "重试",
    "Thanks for singing": "谢谢你来唱歌",
    "The host ended tonight's session.": "主持人结束了今晚的场次。",
    "The session seems to have ended": "场次似乎已经结束",
    "Karustoke stopped answering. It may be restarting.": "Karustoke 没有回应，可能正在重新启动。",
    "You sang 1 song": "你唱了 1 首歌",
    "You sang {count} songs": "你唱了 {count} 首歌",
    "song": "首歌",
    "songs": "首歌",
    "singer": "位演唱者",
    "singers": "位演唱者",
    "minutes": "分钟",
    "hours": "小时",
    "Karustoke was updated": "Karustoke 已更新",
    "Reload": "重新载入",
    "Ended": "已结束",
    "Sync by tapping": "点按歌词对时",
    "Lyrics preview. Open Sync by tapping": "歌词预览。打开点按歌词对时",
    "Tap a line as the singer starts it": "歌手唱到哪一句，就在那一句开始时点它",
    "Paused. Tap the line that starts right here, for exact timing": "已暂停。点从这里开始的那一句，时间最准确",
    "Lyrics start in {time}": "歌词将在 {time} 后开始",
    "Next line in {seconds} s": "{seconds} 秒后下一句",
    "Intro": "前奏",
    "End of lyrics": "歌词结束",
    "Back to now": "回到当前",
    "Nudge": "微调",
    "Lyrics now {offset}": "歌词现在{offset}",
    "Timing already matches": "时间已经对上了",
    "These lyrics may be for another version of the song": "这份歌词可能属于这首歌的另一个版本",
    "Download again": "重新下载",
    "Download again in HD": "重新下载高清版",
    "Download {title} again in HD": "重新下载 {title} 的高清版",
    "Download {title} again?": "重新下载 {title}？",
    "A copy up to 1080p replaces this one once it finishes. Its lyrics stay. One song at a time, so YouTube is less likely to block this server.": "下载完成后，最高 1080p 的新版本会替换这一份，歌词会保留。一次只下载一首，以免 YouTube 屏蔽这台服务器。",
    "Downloading a better copy · {title}": "正在下载更清晰的版本 · {title}",
    "Check loudness again": "重新检测响度",
    "Check the loudness of {title} again": "重新检测 {title} 的响度",
    "Try instrumental again": "重新制作伴奏",
    "Try the instrumental for {title} again": "重新制作 {title} 的伴奏",
    "Original key and tempo": "恢复原调和原速",
    "Singers in the room": "在场的演唱者",
    "Only you so far. Guests show up here once they scan the QR on the TV.": "目前只有你。来宾扫描电视上的二维码后会显示在这里。",
    "Adding songs for": "点歌给",
    "Sung by": "演唱者",
    "Me ({name})": "我（{name}）",
    "Rename {name}": "重命名 {name}",
    "Remove {name}": "移除 {name}",
    "Remove {name}?": "移除 {name}？",
    "Rename singer": "重命名演唱者",
    "Remove singer?": "移除演唱者？",
    "Remove singer": "移除演唱者",
    "Name shown in the queue and on the TV": "显示在队列和电视上的姓名",
    "{name}'s {count} waiting songs leave the queue too. They can join again by scanning the QR on the TV.": "{name} 排队中的 {count} 首歌也会被移除。对方可再次扫描电视上的二维码加入。",
    "{name} has no waiting songs. They can join again by scanning the QR on the TV.": "{name} 没有排队中的歌。对方可再次扫描电视上的二维码加入。",
    "Added for {singer} · {title}": "已为 {singer} 添加 · {title}",
    "That singer has left the session.": "该演唱者已离开。",
    "That singer is on the mic. Try again once their song ends.": "该演唱者正在演唱，请在歌曲结束后再试。",
    "Karaoke": "卡拉OK",
    "Karaoke host controls": "卡拉OK主持人控制台",
    "Host controls": "主持人控制台",
    "Guest pages": "点歌页面",
    "Join karaoke": "加入卡拉OK",
    "Scan the QR on the TV or open a shared invitation link to join this session.": "扫描电视上的二维码，或打开分享的邀请链接加入本次活动。",
    "Connecting": "正在连接",
    "Reconnecting": "正在重新连接",
    "Live": "已连接",
    "Join required": "需要邀请",
    "Waiting for the session": "等待连接",
    "Waiting for the session…": "等待连接…",
    "Connecting to the session…": "正在连接…",
    "Session": "会话",
    "Session playback": "当前播放",
    "Open Host Controls": "打开主持人控制台",
    "Return to Guest mode": "返回点歌模式",
    "Open TV display": "打开电视画面",
    "TV display": "电视画面",
    "Show join QR on TV": "在电视上显示加入二维码",
    "The join QR is shown while the TV is idle.": "电视空闲时会显示加入二维码。",
    "Your profile": "个人资料",
    "Profile picture": "头像",
    "Default": "默认",
    "Cat": "猫",
    "Fox": "狐狸",
    "Bear": "熊",
    "Owl": "猫头鹰",
    "Singer name": "演唱者姓名",
    "Your singer name": "你的演唱者姓名",
    "Your name appears in the queue and on the TV.": "你的姓名将显示在点歌队列和电视上。",
    "Save": "保存",
    "Enter a name of 1–80 characters.": "请输入 1–80 个字符的姓名。",
    "Library": "曲库",
    "Song library": "歌曲库",
    "Search songs by title": "按歌名搜索",
    "Search by song title": "按歌名搜索",
    "Sort by": "排序",
    "Title A–Z": "歌名 A–Z",
    "Title Z–A": "歌名 Z–A",
    "Folder": "文件夹",
    "All folders": "所有文件夹",
    "Library root": "曲库根目录",
    "Waiting for the library": "等待曲库",
    "Loading songs…": "正在加载歌曲…",
    "Searching…": "正在搜索…",
    "Scanning the library…": "正在扫描曲库…",
    "The latest scan failed. Previous results are still available.": "最近一次扫描失败，仍可使用之前的结果。",
    "The host has yet to set a song folder.": "主持人尚未设置歌曲文件夹。",
    "{count} paths skipped during the scan.": "扫描时跳过了 {count} 个路径。",
    "No songs found.": "未找到歌曲。",
    "Search unavailable. Try again.": "搜索暂时不可用，请重试。",
    "Load more": "加载更多",
    "Rescan library": "重新扫描曲库",
    "Add": "添加",
    "Add {title}": "添加 {title}",
    "Added · {title}": "已添加 · {title}",
    "Clear search": "清除搜索",
    "Skipped · {title}": "已跳过 · {title}",
    "Skipped": "已跳过",
    "Undo": "撤销",
    "Couldn’t undo the skip. The next song has already moved on.": "无法撤销跳过。下一首歌已经开始了。",
    "Vocal separator unavailable on this host": "此主机无法使用人声分离",
    "{count} preparing": "{count} 首正在制作伴奏",
    "{count} waiting to prepare": "{count} 首等待制作伴奏",
    "{count} with no room for an instrumental": "{count} 首因缓存已满无法制作伴奏",
    "{count} failed to prepare": "{count} 首伴奏制作失败",
    "Downloading · In queue": "正在下载 · 已排队",
    "Rename": "重命名",
    "Edit details": "编辑信息",
    "Edit details of {title}": "编辑 {title} 的信息",
    "How the song shows on the Songs page. The file keeps its name.": "歌曲在歌曲页上的显示方式。文件名不变。",
    "Song name": "歌名",
    "Artist": "歌手",
    "Use the automatic name": "使用自动识别的名称",
    "Refresh cover and views from YouTube": "从 YouTube 刷新封面和播放量",
    "Song details saved": "歌曲信息已保存",
    "Pause AI titles": "暂停 AI 识别歌名",
    "Resume AI titles": "继续 AI 识别歌名",
    "{split} split, {waiting} waiting": "已识别 {split} 首，待识别 {waiting} 首",
    "AI titles paused · {counts}": "AI 识别歌名已暂停 · {counts}",
    "AI titles can't reach Ollama. Trying again at {time}.": "AI 识别歌名连不上 Ollama，将于 {time} 重试。",
    "AI titles · {model} · {counts}": "AI 识别歌名 · {model} · {counts}",
    "{count} kept as they were": "{count} 首保持原样",
    "AI guess": "AI 猜测",
    "Ask the AI again": "让 AI 重新识别",
    "Asking the AI again. The name follows when it answers.": "已让 AI 重新识别，歌名会在它回答后更新。",
    "Asked YouTube again. The cover and views follow when YouTube allows.": "已重新向 YouTube 请求，封面和播放量会在 YouTube 允许时更新。",
    "Rename song": "重命名歌曲",
    "Rename {title}": "重命名 {title}",
    "New title": "新歌名",
    "Enter a shorter, nonempty title.": "请输入较短且非空的歌名。",
    "Delete": "删除",
    "Delete song": "删除歌曲",
    "Delete song?": "删除歌曲？",
    "Delete {title}": "删除 {title}",
    "Permanently delete": "永久删除",
    "and its matching subtitle files.": "及其匹配的字幕文件。",
    "The library changed. Review the song before deleting.": "曲库已更改，请确认歌曲后再删除。",
    "Queue": "队列",
    "Open Queue": "打开队列",
    "Coming up": "待唱歌曲",
    "Waiting for the queue": "等待队列",
    "Pending requests": "待唱点歌",
    "No pending songs": "暂无待唱歌曲",
    "No songs waiting": "暂无待唱歌曲",
    "Up": "上移",
    "Down": "下移",
    "Remove": "移除",
    "Remove {title}": "移除 {title}",
    "Move {title} up": "上移 {title}",
    "Move {title} down": "下移 {title}",
    "Drag to reorder": "拖动调整顺序",
    "Clear queue": "清空队列",
    "Clear pending songs?": "清空待唱歌曲？",
    "The current song stays in the player.": "当前歌曲将继续播放。",
    "The queue changed. Review it before clearing.": "队列已更改，请确认后再清空。",
    "Pick a song to get started": "选择歌曲开始演唱",
    "Now playing": "正在播放",
    "Up next": "下一首",
    "Loading": "正在加载",
    "Paused": "已暂停",
    "Pause": "暂停",
    "Resume": "继续",
    "Play": "播放",
    "Skip": "切歌",
    "Skip song": "切歌",
    "Restart": "重唱",
    "Volume": "音量",
    "Seek": "进度",
    "Playback position": "播放进度",
    "Playback controls": "播放控制",
    "Shared playback": "共享播放",
    "Shared audio": "共享音轨",
    "Original": "原唱",
    "Instrumental": "伴奏",
    "Instrumental preparation is unavailable on this host.": "此主机不支持伴奏制作。",
    "Waiting to prepare": "等待制作伴奏",
    "No room for instrumental": "缓存已满，无法制作伴奏",
    "No room": "缓存已满",
    "Instrumental made when queued": "点歌后制作伴奏",
    "The instrumental cache is full. Queued songs still get one by replacing the instrumentals sung longest ago. To keep more, raise KARAOKE_SEPARATOR_CACHE_BYTES in .env and restart.": "伴奏缓存已满。点播的歌曲仍会制作伴奏，并替换最久没唱的伴奏。如需保留更多，请在 .env 中调大 KARAOKE_SEPARATOR_CACHE_BYTES 后重启。",
    "Room audio": "房间音轨",
    "Waiting": "等待中",
    "Preparing": "正在制作",
    "Couldn’t prepare": "无法制作",
    "Switches when ready": "准备好后切换",
    "Switched to Instrumental": "已切换到伴奏",
    "Preparing instrumental": "正在制作伴奏",
    "Instrumental ready": "伴奏已就绪",
    "Couldn’t prepare instrumental": "伴奏制作失败",
    "Playback settings": "播放设置",
    "Shared playback settings": "共享播放设置",
    "Pitch": "音调",
    "Pitch in semitones": "音调（半音）",
    "Tempo": "速度",
    "Tempo percentage": "速度百分比",
    "Subtitles": "字幕",
    "Off": "关闭",
    "Embedded: {label}": "内嵌：{label}",
    "Local: {label}": "本地：{label}",
    "Find lyrics": "查找歌词",
    "Song or artist": "歌曲或歌手",
    "Tap to include or leave out": "点按选择要搜索的词",
    "Search for": "搜索内容",
    "Edited by hand": "已手动修改",
    "Use pills again": "改回按词选择",
    "Matches": "相符",
    "Searched for": "已搜索",
    "Change search": "修改搜索",
    "Search again with": "换个词搜索",
    "Only “{word}”": "只搜“{word}”",
    "Find other lyrics": "查找其他歌词",
    "Big move: these lyrics may be for another version": "移动较大：这份歌词可能属于其他版本",
    "Use lyrics · {duration}": "使用歌词 · {duration}",
    "Find": "查找",
    "Recording": "录音版本",
    "Use lyrics": "使用歌词",
    "Finding synchronized lyrics…": "正在查找同步歌词…",
    "Choose the matching recording.": "请选择匹配的录音版本。",
    "Choose the matching recording · video {duration}": "请选择匹配的录音版本 · 视频 {duration}",
    "No synchronized lyrics found.": "未找到同步歌词。",
    "Couldn’t reach LRCLIB. Try again.": "无法连接 LRCLIB，请重试。",
    "LRCLIB took too long. Try again.": "LRCLIB 请求超时，请重试。",
    "LRCLIB returned unusable data. Try again.": "LRCLIB 返回了无效数据，请重试。",
    "LRCLIB is busy. Try again later.": "LRCLIB 繁忙，请稍后重试。",
    "Saving lyrics…": "正在保存歌词…",
    "Lyrics selected.": "已选择歌词。",
    "Couldn’t activate lyrics. Try again.": "无法启用歌词，请重试。",
    "Lyric timing": "歌词同步",
    "Lyrics on TV": "电视歌词",
    "Kept for future sessions": "以后的会话也会保留",
    "Size": "大小",
    "Position": "位置",
    "Lyric size": "歌词大小",
    "Lyric position": "歌词位置",
    "Small": "小",
    "Medium": "中",
    "Large": "大",
    "Extra large": "特大",
    "Bottom": "底部",
    "Top": "顶部",
    "Top keeps lyrics clear of subtitles in the video": "放在顶部可避开视频自带的字幕",
    "Move lyrics earlier by 50 ms": "歌词提前 50 毫秒",
    "Move lyrics later by 50 ms": "歌词延后 50 毫秒",
    "Video timing": "视频同步",
    "Video timing relative to audio": "视频与音频同步",
    "Move video earlier by 50 ms": "视频提前 50 毫秒",
    "Move video later by 50 ms": "视频延后 50 毫秒",
    "{offset} ms earlier": "提前 {offset} 毫秒",
    "{offset} ms later": "延后 {offset} 毫秒",
    "0 ms": "0 毫秒",
    "Reset": "重置",
    "Reset all": "全部重置",
    "Automatic loudness leveling": "自动响度均衡",
    "Advanced normalization settings": "高级响度设置",
    "These settings apply to both Original and Instrumental audio. Each variant is analyzed and normalized independently.": "这些设置适用于原唱和伴奏。每种音轨独立分析和均衡。",
    "Target loudness": "目标响度",
    "Maximum boost": "最大增益",
    "Maximum reduction": "最大衰减",
    "Quiet-section threshold": "安静段落阈值",
    "True peak ceiling": "真峰值上限",
    "Smoothing": "平滑时间",
    "Decrease {label}": "降低{label}",
    "Increase {label}": "提高{label}",
    "Waiting for analysis": "等待分析",
    "Low quality": "低画质",
    "Analyzing…": "正在分析…",
    "Analysis unavailable": "无法分析",
    "Bypassed for this session": "本次会话已关闭均衡",
    "Leveling active": "响度均衡已启用",
    "Enabled": "已启用",
    "Leveling unconfirmed": "响度均衡未确认",
    "Analysis unavailable; playing unprocessed audio": "无法分析，正在播放未经处理的音频",
    "Waiting for analysis; playing unprocessed audio": "等待分析，正在播放未经处理的音频",
    "Silent": "静音",
    "YouTube downloads": "YouTube 下载",
    "YouTube results": "YouTube 搜索结果",
    "YouTube video link": "YouTube 视频链接",
    "YouTube video {id}": "YouTube 视频 {id}",
    "Search YouTube": "搜索 YouTube",
    "Search": "搜索",
    "Download options": "下载选项",
    "Video quality": "视频画质",
    "Best available": "最佳画质",
    "Up to 720p": "最高 720p",
    "Up to 360p": "最高 360p",
    "Include creator captions when available": "包含创作者提供的字幕（如有）",
    "Creator captions": "创作者字幕",
    "Captions off": "不下载字幕",
    "Paste a video link": "粘贴视频链接",
    "Download": "下载",
    "Download and queue": "下载并点歌",
    "Download {title} and add it to the queue": "下载 {title} 并加入队列",
    "Active downloads": "进行中的下载",
    "Download details": "下载详情",
    "Download queued.": "下载已排队。",
    "Downloading…": "正在下载…",
    "Download added to the song library.": "下载已添加至曲库。",
    "Download failed.": "下载失败。",
    "Download cancelled by the host.": "主持人已取消下载。",
    "Download timed out. Try again.": "下载超时，请重试。",
    "YouTube is blocking downloads from this server for now. Try again later.": "YouTube 暂时阻止此服务器下载，请稍后再试。",
    "The download queue is full. Try again in a moment.": "下载队列已满，请稍后重试。",
    "Wait for your current download to finish.": "请等待当前下载完成。",
    "Downloads are unavailable on this host.": "此主机不支持下载。",
    "Enter a valid YouTube video link.": "请输入有效的 YouTube 视频链接。",
    "Couldn’t request the download.": "无法请求下载。",
    "YouTube downloads are unavailable on this host.": "此主机不支持 YouTube 下载。",
    "Enter a search of 1–128 characters.": "请输入 1–128 个字符的搜索内容。",
    "Searching YouTube…": "正在搜索 YouTube…",
    "YouTube search is busy. Try again shortly.": "YouTube 搜索繁忙，请稍后重试。",
    "YouTube search timed out. Try again.": "YouTube 搜索超时，请重试。",
    "Downloads join the karaoke queue immediately.": "下载请求会立即加入点歌队列。",
    "No YouTube results found.": "未找到 YouTube 搜索结果。",
    "YouTube search unavailable. Try again.": "YouTube 搜索暂时不可用，请重试。",
    "Cancel download for {title}": "取消下载 {title}",
    "Cancel download": "取消下载",
    "Details": "详情",
    "Dismiss": "关闭",
    "Dismiss download success message": "关闭下载成功提示",
    "Retry download": "重试下载",
    "Cancel": "取消",
    "Close": "关闭",
    "Couldn’t change the shared playback settings.": "无法更改共享播放设置。",
    "Couldn’t seek in the current song.": "无法调整当前歌曲的播放进度。",
    "Couldn’t switch the shared audio.": "无法切换共享音轨。",
    "This connection cannot do that.": "当前连接无权执行此操作。",
    "The session changed. Try again after it reconnects.": "会话已更改，请重新连接后再试。",
    "The request ID was already used. Try again.": "请求编号已使用，请重试。",
    "The server is busy. Try again shortly.": "服务器繁忙，请稍后重试。",
    "The request was invalid.": "请求无效。",
    "That song is no longer in the library.": "该歌曲已不在曲库中。",
    "That request is no longer in the queue.": "该点歌已不在队列中。",
    "That request cannot move to its own position.": "无法将点歌移动到自身位置。",
    "The requested audio is unavailable for this song.": "该歌曲没有所请求的音轨。",
    "That control is unavailable right now.": "此控制目前不可用。",
    "Downloads are unavailable.": "下载暂时不可用。",
    "That download has already ended.": "该下载已经结束。",
    "The library is unavailable.": "曲库暂时不可用。",
    "This song is playing or queued. Try again once the requests have cleared.": "该歌曲正在播放或排队，请等待点歌结束后重试。",
    "A video or subtitle name is already in use.": "视频或字幕文件名已被占用。",
    "Could not delete the song. Check subtitle ownership and library write permissions.": "无法删除歌曲，请检查字幕归属和曲库写入权限。",
    "Could not rename the song. Check the library files and write permissions.": "无法重命名歌曲，请检查曲库文件和写入权限。",
    "The server could not complete the request.": "服务器无法完成请求。",
    "A song file could not be opened.": "无法打开歌曲文件。",
    "The player exited unexpectedly.": "播放器意外退出。",
    "A playback operation failed.": "播放操作失败。",
    "Connection interrupted. Check the queue after reconnecting before trying again.": "连接中断，请重新连接并检查队列后再试。",
    "Playback failed.": "播放失败。",
    "The request was rejected.": "请求被拒绝。",
    "Requests are still in progress. Try again shortly.": "请求仍在处理中，请稍后重试。",
    "Enable JavaScript to join the session.": "请启用 JavaScript 以加入会话。",
    // Layered karaoke-night interface (D22).
    "+ Add": "+ 点歌",
    "✓ Added": "✓ 已点",
    "+ Find songs": "+ 找歌",
    "A practice loop needs at least one second.": "练习循环至少需要一秒。",
    "Adjust this song ›": "调整这首歌 ›",
    "Adjust ›": "调整 ›",
    "Advanced · Video timing": "高级 · 视频时间",
    "After {singer}": "在 {singer} 之后",
    "Clear all waiting songs?": "清空所有等待中的歌曲？",
    "Clear pending songs": "清空待唱歌曲",
    "Download & queue": "下载并点歌",
    "Downloading": "正在下载",
    "Drag to seek": "拖动以跳转",
    "Earlier": "提前",
    "Later": "延后",
    "Edit": "编辑",
    "Edit {title}": "编辑 {title}",
    "End loop": "结束循环",
    "Find songs": "找歌",
    "From": "从",
    "To": "到",
    "Get ready to sing": "准备开唱",
    "Guest": "来宾",
    "Host": "主持人",
    "In the library": "曲库中",
    "New this week": "本周新歌",
    "Recently added": "最近添加",
    "Artists": "歌手",
    "More like {title}": "更多类似「{title}」",
    "Popular on YouTube": "YouTube 热门",
    "See all": "查看全部",
    "See all: {row}": "查看全部：{row}",
    "Show songs by {artist}": "显示 {artist} 的歌曲",
    "{views} views": "{views} 次观看",
    "All": "全部",
    "English": "英文",
    "Ready to sing": "伴奏已就绪",
    "Find an artist": "查找歌手",
    "Back": "返回",
    "Sung tonight": "今晚唱过",
    "Room favourites": "大家最爱",
    "Not sung in a while": "好久没唱",
    "Last sung {date}": "上次唱于 {date}",
    "Never sung": "从未唱过",
    "Library is over its size limit": "曲库超出容量上限",
    "Songs to delete": "可删除的歌曲",
    "{used} of {limit}. Deleting these least-sung songs brings it back under. A deleted song has to be downloaded again, and YouTube may block that.": "已用 {used}，上限 {limit}。删除这些最少唱的歌曲即可回到上限以内。删除后需要重新下载，而 YouTube 可能会阻止下载。",
    "{used} of {limit}. Every song left to choose from is playing or queued.": "已用 {used}，上限 {limit}。其余可选的歌曲都在播放或排队中。",
    "Sung {count} times": "唱过 {count} 次",
    "{count} in a row": "连唱 {count} 首",
    "{count} songs tonight": "今晚第 {count} 首",
    "Sung once": "唱过 1 次",
    "Filter songs": "筛选歌曲",
    "Karaoke night": "卡拉OK之夜",
    "Key": "音调",
    "Key down one semitone": "降低一个半音",
    "Key up one semitone": "升高一个半音",
    "Looking for another version?": "想找其他版本？",
    "Loop end": "循环结束",
    "Loop start": "循环开始",
    "Loop last 10s": "循环最后 10 秒",
    "Lyric track": "歌词轨道",
    "Lyrics": "歌词",
    "Move down": "下移",
    "Move up": "上移",
    "Move lyrics earlier by 1 s": "歌词提前 1 秒",
    "Move lyrics later by 1 s": "歌词延后 1 秒",
    "Next": "下一位",
    "Next to sing": "下一位演唱",
    "No library match": "曲库中没有匹配",
    "Now Playing": "正在播放",
    "Playing": "播放中",
    "Offline · YouTube is unavailable. Library songs still work.": "离线 · YouTube 不可用。曲库歌曲仍可点唱。",
    "On the mic": "正在演唱",
    "Pick a song": "选一首歌",
    "Pick the first song": "选第一首歌",
    "Playback": "播放",
    "Practice loop": "练习循环",
    "Preview YouTube link": "预览 YouTube 链接",
    "Quality & captions": "画质与字幕",
    "Queue request": "点歌请求",
    "Ready to sing?": "准备好唱了吗？",
    "Remove request": "移除点歌",
    "Reset timing": "重置时间",
    "Return to Songs and Queue": "返回歌曲和队列",
    "Reveal Now Playing": "显示正在播放",
    "Room is quiet": "现场很安静",
    "Room volume": "现场音量",
    "Seek song": "跳转歌曲",
    "Show Host controls": "显示主持人控制",
    "Enter the host PIN": "输入主持人 PIN",
    "The host set a PIN for Host controls. You only enter it once tonight.": "主持人为主持人控制设置了 PIN。今晚只需输入一次。",
    "Host PIN": "主持人 PIN",
    "Open Host controls": "打开主持人控制",
    "That PIN isn’t right. Try again.": "PIN 不正确，请再试一次。",
    "Too many wrong tries. Try again in {seconds} seconds.": "错误次数太多，请在 {seconds} 秒后再试。",
    "Show join code on TV": "在电视上显示加入码",
    "Streak counter on TV": "电视上的连唱计数",
    "Tonight only. Streaks keep counting.": "仅限今晚。连唱照常计数。",
    "Song controls": "歌曲控制",
    "Song, artist or YouTube link": "歌名、歌手或 YouTube 链接",
    "Songs": "歌曲",
    "Songs and Queue": "歌曲和队列",
    "Sort and folders": "排序和文件夹",
    "Sound": "声音",
    "Swipe left or right for song controls": "左右滑动切换歌曲控制",
    "Tempo down 5%": "速度降低 5%",
    "Tempo up 5%": "速度提高 5%",
    "The queue is empty.": "队列是空的。",
    "No lyrics for this song yet": "这首歌还没有歌词",
    "Nothing playing": "暂无播放",
    "What will you sing": "今晚你想唱什么",
    "Who’s next?": "下一位是谁？",
    "You": "你",
    "Your next song": "你的下一首歌",
    "Your session": "你的会话",
    "Your turn": "轮到你了",
    "ahead": "位在前",
    "up": "上场",
    "{amount} earlier": "提前 {amount}",
    "{amount} later": "延后 {amount}",
    "{count} songs": "{count} 首歌",
    "{offset} ms": "{offset} 毫秒",
    "{seconds} s": "{seconds} 秒",
    "{singer} on the mic": "{singer} 正在演唱",
    "−1 s": "−1 秒",
    "+1 s": "+1 秒",
    "−50 ms": "−50 毫秒",
    "+50 ms": "+50 毫秒",
    "−5s": "−5 秒",
    "+5s": "+5 秒",
    "What should the TV call you?": "电视上怎么称呼你?",
    "It shows in the queue and on the TV when it’s your turn.": "轮到你时,队列和电视上都会显示这个名字。",
    "Start singing": "开始唱歌",
    "Add a singer without a phone": "添加没有手机的演唱者",
    "You add songs for them. The TV uses this name.": "由你替他们点歌,电视上显示这个名字。",
    "Add singer": "添加演唱者",
    "Add someone without a phone": "添加没有手机的人",
    "+ Someone without a phone": "+ 没有手机的人",
    "No phone": "没有手机",
    "Change": "更改",
    "Saved. The TV shows you as {name}.": "已保存。电视上会显示为 {name}。",
    "{name} can sing now. Pick their songs with Adding songs for.": "{name} 可以唱了。用“点歌给”替他们点歌。",
    "You’re {name} again tonight": "今晚你还是 {name}",
    "Someone here is already called {name}. An initial helps the TV tell you apart.": "这里已经有人叫 {name} 了。加个首字母,电视上就能分清你们。",
    "Not now": "暂不",
    "You can change it later from your name at the top right.": "之后可以点右上角你的名字来更改。",
    "Leave and forget me": "离开并忘记我",
    "Leave tonight?": "今晚要离开吗?",
    "Your waiting songs come out of the queue, and this phone forgets your name. You can join again from the QR on the TV.": "你排队中的歌会移出队列,这部手机也会忘记你的名字。你可以再扫电视上的二维码加入。",
    "You can leave once your song ends.": "等你的歌唱完后才能离开。",
    "Couldn’t leave just now. Try again.": "暂时无法离开,请再试一次。",
};

const localeKey = "karaoke.locale";

export function resolveLocale(saved, languages) {
    if (saved === "en" || saved === "zh-CN") return saved;
    for (const language of languages) {
        const base = language.toLowerCase().split("-")[0];
        if (base === "zh") return "zh-CN";
        if (base === "en") return "en";
    }
    return "en";
}

const slotPattern = /\{(\w+)\}/g;

/// The `{name}` slots in a line.
export function slotNames(line) {
    return [...line.matchAll(slotPattern)].map(match => match[1]);
}

/// Looks a line up: the host's wording for this language first, then the built-in text. The
/// host's line is skipped when empty, or when it names a slot this call does not fill.
export function createTranslator(locale, lines = WORDING.lines) {
    const mine = lines?.[locale] ?? {};
    return (message, values = {}) => {
        const builtIn = locale === "zh-CN" && Object.hasOwn(chinese, message) ? chinese[message] : message;
        const custom = Object.hasOwn(mine, message) && typeof mine[message] === "string" ? mine[message] : "";
        const usable = custom.trim() && slotNames(custom).every(name => Object.hasOwn(values, name));
        const template = usable ? custom : builtIn;
        return template.replace(slotPattern, (match, key) => Object.hasOwn(values, key) ? values[key] : match);
    };
}

/// What the host's Setup screen says about the wording file: how many lines it changes, and
/// the lines that match nothing in this build or name a slot the app does not fill.
export function wordingChecks(lines = WORDING.lines, tv = WORDING.tv) {
    const known = new Set([...Object.keys(chinese), ...tv]);
    const unmatched = new Set();
    const badSlots = new Set();
    let changed = 0;
    for (const entries of Object.values(lines ?? {})) {
        for (const [line, text] of Object.entries(entries ?? {})) {
            changed += 1;
            if (!known.has(line)) {
                unmatched.add(line);
                continue;
            }
            const allowed = new Set(slotNames(line));
            if (slotNames(String(text)).some(name => !allowed.has(name))) badSlots.add(line);
        }
    }
    return { changed, unmatched: [...unmatched], badSlots: [...badSlots] };
}

/// A TOML basic string, with the escapes TOML needs.
export function tomlString(text) {
    const escaped = [...text].map(character => {
        const code = character.codePointAt(0);
        if (character === "\\") return "\\\\";
        if (character === "\"") return "\\\"";
        if (character === "\n") return "\\n";
        if (character === "\t") return "\\t";
        if (code < 0x20 || code === 0x7f) return `\\u${code.toString(16).padStart(4, "0")}`;
        return character;
    }).join("");
    return `"${escaped}"`;
}

const FILE_HEADER = [
    "# Karustoke wording file",
    "# Save it as karustoke-wording.toml in your song library folder, then restart Karustoke.",
    "# Left of = is the line as Karustoke has it in English. Right of = is what to show.",
    "# Remove the # at the start of a line to use it, then change the text in the second quotes.",
    "# Keep {name}, {title} and the other slots. Karustoke fills them in.",
    "# \\n starts a new line on the TV. The TV shows English only, so it reads [en].",
    "# A line you leave alone, or get wrong, keeps its built-in text.",
];

/// The wording file the Setup screen offers: every line, commented out, with the host's own
/// lines filled in and switched on, grouped by where they show.
export function wordingFile(lines = WORDING.lines, tv = WORDING.tv) {
    const phone = Object.keys(chinese);
    const phoneLines = new Set(phone);
    const tvOnly = tv.filter(line => !phoneLines.has(line));
    const out = [...FILE_HEADER];
    const section = (language, groups, builtIn) => {
        const entries = lines?.[language] ?? {};
        out.push("", `[${language}]`);
        const listed = new Set();
        for (const [title, keys] of groups) {
            out.push("", `# ${title}`);
            for (const key of keys) {
                listed.add(key);
                const own = Object.hasOwn(entries, key) ? String(entries[key]) : null;
                const entry = `${tomlString(key)} = ${tomlString(own ?? builtIn(key))}`;
                out.push(own === null ? `# ${entry}` : entry);
            }
        }
        const stray = Object.keys(entries).filter(key => !listed.has(key));
        if (stray.length) {
            out.push("", "# Your lines that match nothing in this build. Karustoke skips them.");
            for (const key of stray) out.push(`${tomlString(key)} = ${tomlString(String(entries[key]))}`);
        }
    };
    section("en", [["Phone pages", phone], ["TV", tvOnly]], key => key);
    section("zh-CN", [["Phone pages", phone]], key => chinese[key] ?? key);
    return `${out.join("\n")}\n`;
}

// Translate the initial HTML before the controller inserts any song or participant data.
export function initializeLocalization(lines = WORDING.lines) {
    let saved;
    try {
        saved = localStorage.getItem(localeKey);
    } catch {
        // The URL can retain a choice if browser storage is disabled.
    }
    const locale = resolveLocale(new URL(location.href).searchParams.get("lang") ?? saved, navigator.languages);
    const t = createTranslator(locale, lines);
    document.documentElement.lang = locale;
    const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const text = node.nodeValue.trim();
        if (text) node.nodeValue = node.nodeValue.replace(text, () => t(text));
    }
    for (const element of document.querySelectorAll("[aria-label], [placeholder], [title]")) {
        for (const attr of ["aria-label", "placeholder", "title"]) {
            if (element.hasAttribute(attr)) element.setAttribute(attr, t(element.getAttribute(attr)));
        }
    }
    for (const select of document.querySelectorAll("[data-language]")) {
        select.value = locale;
        select.addEventListener("change", () => {
            const url = new URL(location.href);
            try {
                localStorage.setItem(localeKey, select.value);
                url.searchParams.delete("lang");
            } catch {
                url.searchParams.set("lang", select.value);
            }
            if (url.href === location.href) location.reload();
            else location.replace(url);
        });
    }
    return t;
}
