# Windows migration inventory

The Windows reference is LK Magic 3.12.10, installed package 2026.10.23. Use the Electron archive `resources/app.asar` for behavior. Its SHA-256 is `7313f51d836588de1269565f302fe03c112331aaea7b553616551675161b1e85`. Use the extracted directory only as a reading aid. Compare results on the same photo set before claiming parity.

The packaged JS scan with rust-anything 6.3.0 found 59 files in 10 units (5 ready, 4 caution and 1 blocked). Its obligations ledger lists 266 exports with incomplete coverage. The table below supplements that scan using literal IPC channel names in main and preload, plus statically named Koffi bindings in main. Dynamic names may be absent. Grouping by keyword is for triage. References do not establish reachability or a working replacement.

## Workflows and replacements

| Original workflow | PK-Foto entry points or next task |
| --- | --- |
| Local import and preview | choose_images, read_image, clear_images. Test WIC and individual RAW camera formats. |
| Adjustment presets, undo, crop, masks | web/edit.mjs and web/app.js. Verify color consistency, ICC and original preset compatibility. |
| Local export and source subfolder | choose_output, export, pk-photo-core. Compare naming, collision handling, pending jobs and metadata. |
| AI retouch, people, clothing, background | Establish model I/O, licensed Windows runtime and comparison fixtures. |
| Tethered capture | Validate Canon SDK and other camera backends against actual devices. |
| Account, network storage, synchronization | Define PK-Foto services and migration scope. Keep licensing independent. |
| Activation, updater | authorize, check_version and initialize. Verify in-place Windows upgrade. |

## Dependencies requiring review

- 94 local files in resources/conf/model totaling 1,117,351,984 bytes. None are packaged with PK-Foto. Their presence does not confirm redistribution rights or compatibility.
- Native modules include aipic.dll, libRAWEngine.dll, onnxruntime.dll, DirectML.dll, openvino.dll, opencv_world490.dll and EDSDK.dll. Record vendor distribution terms, runtime versions and architecture before enabling each integration.

## IPC channels (372 distinct names)

The scan found 359 main names and 367 preload names, with 354 in common.

| Suggested area | Channel | Location |
| --- | --- | --- |
| Application | `auto-update:check-update` | main + preload |
| Application | `auto-update:quit-install` | main + preload |
| Application | `canvas:update-reference-view` | main + preload |
| Application | `log:save-log-to-local` | main + preload |
| Application | `log:stat-debug-log` | main + preload |
| Application | `log:stat-log` | main + preload |
| Application | `mainprocess:trans-port` | main |
| Application | `nativecanvas:window-mouse-handle` | main + preload |
| Application | `panel:get-alog-config-data` | main + preload |
| Application | `project:query-apply-info` | main + preload |
| Application | `project:submit-apply-info` | main + preload |
| Application | `set:windows-hide` | main + preload |
| Application | `status-init:set-status-callback` | main + preload |
| Application | `system:before-quit` | main + preload |
| Application | `system:browser-jump` | main + preload |
| Application | `system:check-hardware-specs` | main + preload |
| Application | `system:close-preloading-window` | main + preload |
| Application | `system:get-amis-data` | main + preload |
| Application | `system:get-apaas-params` | main + preload |
| Application | `system:get-app-base` | main + preload |
| Application | `system:get-app-channel-name` | main + preload |
| Application | `system:get-app-systeminformation` | main + preload |
| Application | `system:get-app-version` | main + preload |
| Application | `system:get-complex-setting` | main + preload |
| Application | `system:get-contact-amis-data` | main + preload |
| Application | `system:get-coupon-consume` | main + preload |
| Application | `system:get-curve-data` | main + preload |
| Application | `system:get-enterprise-group-list` | preload |
| Application | `system:get-enterprise-list` | main + preload |
| Application | `system:get-fault-reporting` | main + preload |
| Application | `system:get-free-algorithm-config` | main + preload |
| Application | `system:get-hardware-specs` | main + preload |
| Application | `system:get-header-dropdown-data` | main + preload |
| Application | `system:get-header-hot-activity` | main + preload |
| Application | `system:get-header-hot-crowd_pack` | main + preload |
| Application | `system:get-model-version` | main + preload |
| Application | `system:get-network-status` | main + preload |
| Application | `system:get-operator-panel` | main + preload |
| Application | `system:get-orderlist-amis` | main + preload |
| Application | `system:get-pan-list` | main + preload |
| Application | `system:get-pannel-info` | main + preload |
| Application | `system:get-phone-authorized` | main + preload |
| Application | `system:get-project-banner-data` | main + preload |
| Application | `system:get-recommend-setting` | main + preload |
| Application | `system:get-renderer-end` | main + preload |
| Application | `system:get-revision-voucher` | main + preload |
| Application | `system:get-setting` | main + preload |
| Application | `system:get-space-list` | main |
| Application | `system:get-ten-vouchers` | main + preload |
| Application | `system:load-main-window` | main + preload |
| Application | `system:post-contact-form` | main + preload |
| Application | `system:query-ban-info` | main + preload |
| Application | `system:quit-choice` | main + preload |
| Application | `system:save-img` | main + preload |
| Application | `system:send-phone-code` | main + preload |
| Application | `system:set-auto-launch` | main + preload |
| Application | `system:set-contact-data` | main + preload |
| Application | `system:set-pannel-info` | main + preload |
| Application | `system:set-phone-authorized` | main + preload |
| Application | `system:set-setting` | main + preload |
| Application | `system:set-sign-key` | main + preload |
| Application | `system:show-system-prompt` | main + preload |
| Application | `system:stat-system-info` | main + preload |
| Application | `system:switch-enterprise` | main + preload |
| Application | `system:verify-enterprise` | main + preload |
| Application | `system:zlib-app-logger` | main + preload |
| Application | `test:init-opengl-canvas` | main + preload |
| Application | `window:change-size` | main + preload |
| Application | `window:get-platform` | main |
| Application | `window:is-maximized` | main + preload |
| Application | `window:open-browser` | main + preload |
| Application | `window:open-set-win` | main + preload |
| Camera | `aipic_camera_connect` | main + preload |
| Camera | `aipic_camera_disconnect` | main + preload |
| Camera | `aipic_online_shooting_setting` | main + preload |
| Editing | `aipic_add_virtual_person` | main + preload |
| Editing | `aipic_download_creative_dlink` | main + preload |
| Editing | `aipic_get_ai_creative_file_info` | main + preload |
| Editing | `aipic_merge_person` | main + preload |
| Editing | `aipic_modify_person` | main + preload |
| Editing | `aipic_set_creative_file_status` | main + preload |
| Editing | `aipic_set_creative_get_local_mask_path` | main + preload |
| Editing | `aipic_update_creative_image` | main + preload |
| Editing | `beauty:aipic-export-detect-image` | preload |
| Editing | `beauty:aipic-export-retouch-image` | preload |
| Editing | `beauty:select-algorithms-item` | main + preload |
| Editing | `cloud-space:get-person-quota` | main + preload |
| Editing | `file:add-image-background` | main + preload |
| Editing | `file:add-materials` | main + preload |
| Editing | `file:add-materials-direct` | main + preload |
| Editing | `file:del-image-background` | main + preload |
| Editing | `file:get-image-background` | main + preload |
| Editing | `file:select-materials` | main + preload |
| Editing | `file:upload-materials` | main + preload |
| Editing | `nativecanvas:retouch-image` | main + preload |
| Editing | `nativecanvas:retouch-operation` | main + preload |
| Editing | `person:delete-person-items-by-ids` | main + preload |
| Editing | `person:get-face-list` | main + preload |
| Editing | `person:get-person-items-by-ids` | main + preload |
| Editing | `person:get-person-name` | main + preload |
| Editing | `preset:add-server-preset` | main + preload |
| Editing | `preset:add-server-preset-group` | main + preload |
| Editing | `preset:change-preset-item` | main + preload |
| Editing | `preset:delete-preset-group` | main + preload |
| Editing | `preset:delete-preset-item` | main + preload |
| Editing | `preset:get-preset-group` | main + preload |
| Editing | `preset:get-preset-item` | main + preload |
| Editing | `preset:get-preset-token-config` | main + preload |
| Editing | `preset:get-server-preset-all` | main + preload |
| Editing | `preset:get-server-preset-group` | main + preload |
| Editing | `preset:get-server-preset-list` | main + preload |
| Editing | `preset:insert-preset-group` | main + preload |
| Editing | `preset:insert-preset-item` | main + preload |
| Editing | `preset:parse-token` | main + preload |
| Editing | `preset:rename-preset-group` | main + preload |
| Editing | `preset:share-token` | main + preload |
| Editing | `preset:token-import` | main + preload |
| Editing | `preset:update-server-preset` | main + preload |
| Editing | `preset:update-server-preset-group` | main + preload |
| Editing | `retouch:bg-retouch-task` | main + preload |
| Editing | `retouch:delete-bg-task` | main + preload |
| Editing | `retouch:detect-something` | main + preload |
| Editing | `retouch:detect-something-binary` | main + preload |
| Editing | `retouch:liquid-begin` | main + preload |
| Editing | `retouch:liquid-cancel` | main + preload |
| Editing | `retouch:liquid-confirm` | main + preload |
| Editing | `retouch:liquid-history` | main + preload |
| Editing | `retouch:operate-history-list` | main + preload |
| Editing | `system:get-color-histogram` | main + preload |
| Editing | `system:get-personal-portrait` | main + preload |
| Import and export | `aipic-get-image` | main + preload |
| Import and export | `aipic_get_fileinfo_session` | main + preload |
| Import and export | `aipic_import_task_control_by_picexport_id` | main + preload |
| Import and export | `cache:get-cache-auth-clear-day` | main + preload |
| Import and export | `cloud-space:get-file-list` | main + preload |
| Import and export | `cloud-space:get-file-search-list` | main + preload |
| Import and export | `cloud-space:query-export-files` | main + preload |
| Import and export | `cloud-space:rename-file` | main + preload |
| Import and export | `download-file` | main + preload |
| Import and export | `export:add-export-software` | main + preload |
| Import and export | `export:add-export-task` | main + preload |
| Import and export | `export:create-filepath` | main |
| Import and export | `export:create-share-link` | main + preload |
| Import and export | `export:delete-task` | main + preload |
| Import and export | `export:get-error-detail` | main + preload |
| Import and export | `export:get-export-all-progress` | preload |
| Import and export | `export:get-export-tickets` | main + preload |
| Import and export | `export:get-history-list` | main + preload |
| Import and export | `export:query-exportFile` | main + preload |
| Import and export | `export:query-softpath` | main + preload |
| Import and export | `export:select-application` | main + preload |
| Import and export | `export:store-share` | main + preload |
| Import and export | `export:task-pause` | main + preload |
| Import and export | `export:task-restart` | preload |
| Import and export | `export:task-start` | main + preload |
| Import and export | `export:to-aiphoto` | main + preload |
| Import and export | `export:to-classify` | main + preload |
| Import and export | `export:to-fliter` | main + preload |
| Import and export | `export:to-select` | main + preload |
| Import and export | `export:to-select-cloud` | main + preload |
| Import and export | `file:batch-check-local-file` | main + preload |
| Import and export | `file:batch-refresh-thumbnail-by-path` | main + preload |
| Import and export | `file:choose-file` | main + preload |
| Import and export | `file:choose-folder` | main + preload |
| Import and export | `file:clear-cache` | main + preload |
| Import and export | `file:clear-file-cache` | main + preload |
| Import and export | `file:del-imitation-info` | main + preload |
| Import and export | `file:delete-file` | main + preload |
| Import and export | `file:drag-choose-folder` | main + preload |
| Import and export | `file:ext-json` | main + preload |
| Import and export | `file:folder-stat` | main + preload |
| Import and export | `file:generate-file-thumbnail` | main + preload |
| Import and export | `file:get-file-base64` | preload |
| Import and export | `file:get-file-cache` | main + preload |
| Import and export | `file:get-file-detection` | main + preload |
| Import and export | `file:get-file-list` | main + preload |
| Import and export | `file:get-filter-image-list` | main + preload |
| Import and export | `file:get-filter-img-exif-info` | main + preload |
| Import and export | `file:get-generate-thumbnail` | main + preload |
| Import and export | `file:get-img-RGBA` | preload |
| Import and export | `file:get-img-exif-info` | main + preload |
| Import and export | `file:get-imitation-info` | main + preload |
| Import and export | `file:get-multi-file-list` | main + preload |
| Import and export | `file:import-choose-folder` | main + preload |
| Import and export | `file:import-file` | main + preload |
| Import and export | `file:insert-file-cache` | main + preload |
| Import and export | `file:is-local-file` | main + preload |
| Import and export | `file:modify-file-detection` | main + preload |
| Import and export | `file:modify-file-detection-feedback` | main + preload |
| Import and export | `file:modify-file-item` | main + preload |
| Import and export | `file:modify-file-item-mark` | main + preload |
| Import and export | `file:modify-filter-image-item` | main + preload |
| Import and export | `file:open-path` | main + preload |
| Import and export | `file:pasted-file-cache` | main + preload |
| Import and export | `file:preheat-pic-preview` | main + preload |
| Import and export | `file:read-drag-file-list` | main + preload |
| Import and export | `file:redo-file-cache` | main + preload |
| Import and export | `file:relink-local-file` | main + preload |
| Import and export | `file:select-image-path` | main + preload |
| Import and export | `file:show-item-in-folder` | main + preload |
| Import and export | `file:sync-file-cache` | main |
| Import and export | `file:sync-modify-file-detection` | main + preload |
| Import and export | `file:undo-file-cache` | main + preload |
| Import and export | `file:update-list-thumbnail` | main + preload |
| Import and export | `file_filter-img:import-filter-img-file` | main + preload |
| Import and export | `get-user-data-path` | main + preload |
| Import and export | `import:control-tasks` | main + preload |
| Import and export | `import:control-tasks-by-files` | main + preload |
| Import and export | `import:pan-task` | main + preload |
| Import and export | `import:query-pan-dir-count` | main + preload |
| Import and export | `import:query-pan-dir-count-status` | main + preload |
| Import and export | `import:query-pan-tasks` | main + preload |
| Import and export | `import:query-task-count` | main + preload |
| Import and export | `import:upload-pan-task` | main + preload |
| Import and export | `nativecanvas:switch-image` | main + preload |
| Import and export | `pan-share-import:create-upload-task` | preload |
| Import and export | `pan-share-import:query-captcha` | main + preload |
| Import and export | `pan-share-import:query-info` | main + preload |
| Import and export | `pan-share-import:query-list` | main + preload |
| Import and export | `pan-share-import:share-transfer` | main + preload |
| Import and export | `pan-share-import:share-transfer-status` | main + preload |
| Import and export | `pan-share-import:verify-pwd` | main + preload |
| Import and export | `project:create-apaas-project-and-import` | main + preload |
| Import and export | `project:set-pick-photo-set` | main + preload |
| Import and export | `project:upload-image-ocr` | main + preload |
| Import and export | `project_filter-img:add-export-project` | main + preload |
| Import and export | `rongtu:choose-aicreate-file` | main + preload |
| Import and export | `rongtu:get-file-meta` | main + preload |
| Import and export | `rongtu:upload-aicreate-file` | main + preload |
| Import and export | `select-image:activate-invite-code` | main + preload |
| Import and export | `select-image:add-product-to-project` | main + preload |
| Import and export | `select-image:add-shopping-list` | main + preload |
| Import and export | `select-image:copy-select-img-file` | main + preload |
| Import and export | `select-image:delete-image` | main + preload |
| Import and export | `select-image:delete-product-from-project` | main + preload |
| Import and export | `select-image:delete-shopping-list` | main + preload |
| Import and export | `select-image:drag-sort` | main + preload |
| Import and export | `select-image:get-all-list` | main + preload |
| Import and export | `select-image:get-delivered-list` | main + preload |
| Import and export | `select-image:get-image-meta` | main + preload |
| Import and export | `select-image:get-income-unread-count` | main + preload |
| Import and export | `select-image:get-selected-list` | main + preload |
| Import and export | `select-image:get-shopping-list` | main + preload |
| Import and export | `select-image:get-shortur-linfo` | main + preload |
| Import and export | `select-image:get-unread-count` | main + preload |
| Import and export | `select-image:match-source` | main + preload |
| Import and export | `select-image:modify-product-from-project` | main + preload |
| Import and export | `select-image:modify-shopping-list` | main + preload |
| Import and export | `select-image:move-select-img-file` | main + preload |
| Import and export | `select-image:read-project` | main + preload |
| Import and export | `select-image:set-income-read` | main + preload |
| Import and export | `select-image:switch-state` | main + preload |
| Import and export | `spac-image:add-new-folder` | main + preload |
| Import and export | `spac-image:delete-image` | main + preload |
| Import and export | `system:deleteFile` | main + preload |
| Import and export | `system:get-app-path` | main + preload |
| Import and export | `system:get-file-histogram-data` | main + preload |
| Import and export | `system:get-path` | main + preload |
| Import and export | `system:set-cache-auth-clear-day` | main + preload |
| Import and export | `test:get-file-path` | main + preload |
| Import and export | `test:load-file-base64` | main + preload |
| Import and export | `test:load-file-blob` | main + preload |
| Review | `aipic_get_rongtu_info_by_worksapce_id` | main + preload |
| Review | `canvas:set-reference-by-aisimulation` | main + preload |
| Review | `canvas:set-split-view` | main + preload |
| Review | `common:clear-task` | main + preload |
| Review | `common:force_stop_vacuum_db` | main + preload |
| Review | `common:query-database-status` | main + preload |
| Review | `current:switch-canvas-info` | main + preload |
| Review | `current:switch-project-info` | main + preload |
| Review | `history:modify-history` | preload |
| Review | `nativecanvas:canvas-zoom` | main + preload |
| Review | `nativecanvas:change-size` | main + preload |
| Review | `nativecanvas:clear-canvas` | main + preload |
| Review | `operator:switch-algo-lock` | main + preload |
| Review | `project:add-project` | main + preload |
| Review | `project:create-pick-project` | main + preload |
| Review | `project:create-rongtu-project` | main + preload |
| Review | `project:del-rongtu-proj` | main + preload |
| Review | `project:delete-pick-project` | main + preload |
| Review | `project:delete-project` | main + preload |
| Review | `project:get-apaas-project-id` | main + preload |
| Review | `project:get-invite-info` | main + preload |
| Review | `project:get-my-income` | main + preload |
| Review | `project:get-order-info` | main + preload |
| Review | `project:get-pick-mp-qrcode` | main + preload |
| Review | `project:get-pick-project-info` | main + preload |
| Review | `project:get-pick-project-list` | main + preload |
| Review | `project:get-pick-search-list` | main + preload |
| Review | `project:get-project-by-id` | main + preload |
| Review | `project:get-project-list` | main + preload |
| Review | `project:get-refund-status` | main + preload |
| Review | `project:get-rongtu-list` | main + preload |
| Review | `project:get-rongtu-origin-img-list` | main + preload |
| Review | `project:get-rongtu-search-list` | main + preload |
| Review | `project:get_qr_code` | main + preload |
| Review | `project:modify-project` | main + preload |
| Review | `project:refund-order` | main + preload |
| Review | `project:set-pick-project-info` | main + preload |
| Review | `project:set-rongtu-proj` | main + preload |
| Review | `project:text-risk-check` | main + preload |
| Review | `quick:get-conf` | main + preload |
| Review | `quick:report-data` | main + preload |
| Review | `rongtu:allow-create` | main + preload |
| Review | `rongtu:batch-record` | main + preload |
| Review | `rongtu:canvas-storage` | main + preload |
| Review | `rongtu:delete-origin-list` | main + preload |
| Review | `rongtu:delete-result-list` | main + preload |
| Review | `rongtu:get-pub-sticker` | main + preload |
| Review | `rongtu:get-result-list` | main + preload |
| Review | `rongtu:get-sub-sticker` | main + preload |
| Review | `rongtu:imgcreate` | main + preload |
| Review | `rongtu:imgrecreate` | main + preload |
| Review | `rongtu:manage-result-img` | main + preload |
| Review | `set:change:from-main` | main + preload |
| Review | `set:change:from-set` | main + preload |
| Review | `status-handle:pause` | main + preload |
| Review | `status-handle:restart` | main + preload |
| Review | `status-handle:resume` | main + preload |
| Review | `status-handle:start` | main + preload |
| Review | `status-handle:stop` | main + preload |
| Review | `test:string-ipc-time` | main + preload |
| Services | `aipic_get_session_config` | main + preload |
| Services | `aipic_set_session_config` | main + preload |
| Services | `aipic_start_session` | main + preload |
| Services | `aipic_stop_session` | main + preload |
| Services | `auto-update:begin-download` | main + preload |
| Services | `cleanup-login-observers` | preload |
| Services | `cloud-space:copy-netdisk-to-netdisk` | main + preload |
| Services | `cloud-space:copy-netdisk-to-space` | main + preload |
| Services | `cloud-space:delete-shared-space-member` | main + preload |
| Services | `cloud-space:download` | main + preload |
| Services | `cloud-space:get-amis-config` | main + preload |
| Services | `cloud-space:get-async-task-result` | main + preload |
| Services | `cloud-space:get-img-list` | main + preload |
| Services | `cloud-space:msgHasnew` | main + preload |
| Services | `cloud-space:msgList` | main + preload |
| Services | `cloud-space:msgRead` | main + preload |
| Services | `cloud-space:recycle-clear` | main + preload |
| Services | `cloud-space:recycle-delete` | main + preload |
| Services | `cloud-space:recycle-list` | main + preload |
| Services | `cloud-space:recycle-restore` | main + preload |
| Services | `cloud-space:upload` | main + preload |
| Services | `login:autologin` | preload |
| Services | `login:fail` | preload |
| Services | `login:success` | preload |
| Services | `project:cantrycombo-shared-cloud-sapce` | main + preload |
| Services | `project:cloud-space-product-list` | main + preload |
| Services | `project:create-shared-cloud-sapce` | main + preload |
| Services | `project:create-shared-cloud-sapce-link` | main + preload |
| Services | `project:get-shared-cloud-sapce` | main + preload |
| Services | `project:get-user-combo` | main + preload |
| Services | `project:modify-shared-cloud-sapce` | main + preload |
| Services | `project:trycombo-shared-cloud-sapce` | main + preload |
| Services | `project:upload-mp-waterimg` | main + preload |
| Services | `rongtu:del-user-sticker` | main + preload |
| Services | `rongtu:get-user-sticker` | main + preload |
| Services | `system:close-login-page` | main + preload |
| Services | `system:get-apaas-user-data` | main + preload |
| Services | `system:get-disk-info` | main + preload |
| Services | `system:get-disk-space` | main + preload |
| Services | `system:get-login-status` | main + preload |
| Services | `system:get-user-data` | main + preload |
| Services | `system:is-open-at-login` | main + preload |
| Services | `system:is-open-at-user-plan` | main + preload |
| Services | `system:load-login-page` | main + preload |
| Services | `system:logout-login` | main + preload |
| Services | `system:query-user-10-vouchers` | main + preload |
| Services | `system:query-user-order` | main + preload |
| Services | `system:query-user-setting` | main + preload |
| Services | `system:query-user-ticket` | main + preload |
| Services | `system:set-user-plan-setting` | main + preload |

## Native API candidates (157 distinct names)

| Suggested area | Binding |
| --- | --- |
| Application | `aipic_check_hardware_specs` |
| Application | `aipic_electron_begin_uninit` |
| Application | `aipic_get_calculator_config` |
| Application | `aipic_get_calculator_config_version` |
| Application | `aipic_get_complex_setting` |
| Application | `aipic_get_setting` |
| Application | `aipic_get_version` |
| Application | `aipic_global_init` |
| Application | `aipic_global_uninit` |
| Application | `aipic_minos_log` |
| Application | `aipic_minos_logid` |
| Application | `aipic_save_log_to_local` |
| Application | `aipic_set_config` |
| Application | `aipic_set_setting` |
| Application | `aipic_update_apaas_config` |
| Application | `aipic_update_reference_view` |
| Application | `aipic_window_event` |
| Camera | `aipic_camera_connect` |
| Camera | `aipic_camera_disconnect` |
| Camera | `aipic_online_shooting_setting` |
| Editing | `aipic_add_virtual_person` |
| Editing | `aipic_batch_insert_portrait_item` |
| Editing | `aipic_build_back_retouch_task` |
| Editing | `aipic_build_customize_materials` |
| Editing | `aipic_build_figure_backgroud` |
| Editing | `aipic_del_customize_materials` |
| Editing | `aipic_del_figure_backgroud` |
| Editing | `aipic_delete_person` |
| Editing | `aipic_delete_preset_group_item` |
| Editing | `aipic_delete_preset_item` |
| Editing | `aipic_feedback_retouch_files` |
| Editing | `aipic_get_ai_creative_file_info` |
| Editing | `aipic_get_image_backgroud_info` |
| Editing | `aipic_get_material_info` |
| Editing | `aipic_get_performance_defalut_setting` |
| Editing | `aipic_get_person_cache_path` |
| Editing | `aipic_get_person_items` |
| Editing | `aipic_get_person_items_by_id` |
| Editing | `aipic_get_preset_group_item` |
| Editing | `aipic_get_preset_group_item_by_id` |
| Editing | `aipic_insert_preset_group_item` |
| Editing | `aipic_insert_preset_item` |
| Editing | `aipic_merge_person` |
| Editing | `aipic_modify_person` |
| Editing | `aipic_modify_preset_group_item` |
| Editing | `aipic_modify_preset_item` |
| Editing | `aipic_retouch_history` |
| Editing | `aipic_retouch_image` |
| Editing | `aipic_retouch_image_each_sexage` |
| Editing | `aipic_retouch_operation` |
| Editing | `aipic_retouch_switch_image` |
| Editing | `aipic_set_creative_file_status` |
| Editing | `aipic_set_retouched_thumbnail_watermark` |
| Editing | `aipic_share_portrait` |
| Editing | `aipic_sync_portrait_name` |
| Editing | `aipic_update_creative_image` |
| Import and export | `aipic_batch_insert_filelist_item` |
| Import and export | `aipic_batch_insert_filelist_item_multi` |
| Import and export | `aipic_batch_modify_filecache_param` |
| Import and export | `aipic_batch_refresh_thumbnail_by_path` |
| Import and export | `aipic_build_export_task` |
| Import and export | `aipic_build_import_netdisk_task` |
| Import and export | `aipic_build_import_task` |
| Import and export | `aipic_clear_thumbnail_cache` |
| Import and export | `aipic_delete_filelist_item` |
| Import and export | `aipic_delete_workspaceexport_item` |
| Import and export | `aipic_export_tasks_control` |
| Import and export | `aipic_files_exists` |
| Import and export | `aipic_filter_photo_export_other_software` |
| Import and export | `aipic_generate_file_thumbnail` |
| Import and export | `aipic_get_export_fail_info` |
| Import and export | `aipic_get_export_process_info` |
| Import and export | `aipic_get_export_ticket_cost_info` |
| Import and export | `aipic_get_filecache_by_fileid` |
| Import and export | `aipic_get_fileinfo_session` |
| Import and export | `aipic_get_filelist_item_by_id` |
| Import and export | `aipic_get_image` |
| Import and export | `aipic_http_download_file` |
| Import and export | `aipic_img_coder_get_thumbnail_jpg` |
| Import and export | `aipic_import_task_control_by_fileid` |
| Import and export | `aipic_import_task_control_by_picexport_id` |
| Import and export | `aipic_import_task_control_by_taskid` |
| Import and export | `aipic_insert_filecache_item` |
| Import and export | `aipic_insert_picexport_item` |
| Import and export | `aipic_insert_workspaceexport_item` |
| Import and export | `aipic_match_source_files` |
| Import and export | `aipic_modify_filelist_item` |
| Import and export | `aipic_modify_filelist_thumbnail_item` |
| Import and export | `aipic_modify_workspaceexport_item` |
| Import and export | `aipic_operation_filecache_record_by_fileid` |
| Import and export | `aipic_pause_ai_photo` |
| Import and export | `aipic_pic_preview` |
| Import and export | `aipic_relink_local_file` |
| Import and export | `aipic_restart_ai_photo` |
| Import and export | `aipic_resume_ai_photo` |
| Import and export | `aipic_save_image` |
| Import and export | `aipic_select_filelist_item` |
| Import and export | `aipic_select_filelist_item_multi` |
| Import and export | `aipic_select_filelist_item_with_filter` |
| Import and export | `aipic_select_import_and_export_status_count` |
| Import and export | `aipic_select_import_task` |
| Import and export | `aipic_select_picexport_item` |
| Import and export | `aipic_select_workspaceexport_item` |
| Import and export | `aipic_set_ai_photo_callback` |
| Import and export | `aipic_sharelink_query_file_list` |
| Import and export | `aipic_start_ai_photo` |
| Import and export | `aipic_stop_ai_photo` |
| Import and export | `aipic_store_base64_temp_file` |
| Import and export | `aipic_store_thumbnail_jpg` |
| Import and export | `aipic_upload_aicreate_files` |
| Review | `aipic_aes_cbc_decrypt` |
| Review | `aipic_decrypt` |
| Review | `aipic_dectect_task_control` |
| Review | `aipic_delete_workspace_item` |
| Review | `aipic_encrypt` |
| Review | `aipic_feedback_modify_detection` |
| Review | `aipic_free_string` |
| Review | `aipic_get_cmdline` |
| Review | `aipic_get_detection` |
| Review | `aipic_get_img_exif_info` |
| Review | `aipic_get_param_by_id` |
| Review | `aipic_get_rongtu_info_by_worksapce_id` |
| Review | `aipic_get_some_dectect_data` |
| Review | `aipic_get_some_dectect_info` |
| Review | `aipic_get_workspace_item` |
| Review | `aipic_get_workspace_item_by_id` |
| Review | `aipic_insert_workspace_item` |
| Review | `aipic_liquid_begin` |
| Review | `aipic_liquid_cancel` |
| Review | `aipic_liquid_confirm` |
| Review | `aipic_liquid_history` |
| Review | `aipic_modify_detection` |
| Review | `aipic_modify_workspace_item` |
| Review | `aipic_select_algorithms_items` |
| Review | `aipic_set_reference_by_aisimulation` |
| Review | `aipic_set_split_view` |
| Review | `aipic_signature_encrypt` |
| Review | `aipic_switch_space` |
| Review | `aipic_sync_modify_detection` |
| Services | `aipic_build_download_task` |
| Services | `aipic_build_upload_task` |
| Services | `aipic_clear_login_state` |
| Services | `aipic_get_login_auth_param` |
| Services | `aipic_get_session_config` |
| Services | `aipic_http_download_memory` |
| Services | `aipic_http_upload_memory` |
| Services | `aipic_select_download_pic_info_by_taskid` |
| Services | `aipic_set_apaas_login_state` |
| Services | `aipic_set_login_sign_key` |
| Services | `aipic_set_login_state` |
| Services | `aipic_set_session_config` |
| Services | `aipic_sharelink_fetch_captcha` |
| Services | `aipic_sharelink_query_link_info` |
| Services | `aipic_sharelink_verify_pwd` |
| Services | `aipic_start_session` |
| Services | `aipic_stop_session` |
| Services | `aipic_store_share_link_info` |
