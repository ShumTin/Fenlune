Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32
SetDatablockOptimize on
Name "Fenlune"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Fenlune"
BrandingText "Fenlune  ${VERSION}  ·  Windows x64"
!getdllversion "${BIN}\Fenlune.exe" AppVersion_
VIProductVersion "${AppVersion_1}.${AppVersion_2}.${AppVersion_3}.${AppVersion_4}"
VIAddVersionKey "ProductName" "Fenlune"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Fenlune 安装程序"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Fenlune"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!define RECORD "Software\Fenlune\Install"
!define CLASS "Software\Classes\Fenlune.Markdown.Installed"
!define MUI_ICON "..\..\assets\fenlune.ico"
!define MUI_UNICON "..\..\assets\fenlune.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_TEXTCOLOR "1B2743"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装 Fenlune"
!define MUI_WELCOMEPAGE_TEXT "为当前 Windows 用户安装 Fenlune。请先保存文稿并退出正在运行的安装版。$\r$\n$\r$\n安装版将设置、截图和恢复草稿保存在安装目录下的 data 文件夹。升级和卸载会保留这些数据。$\r$\n$\r$\n便携版沿用用户目录中的原有数据，两版互不迁移。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE ChooseLocation
!define MUI_DIRECTORYPAGE_TEXT_TOP "请选择当前用户可以写入的本机安装目录。Fenlune 会在该目录下的 data 文件夹中保存设置、图片和恢复草稿。"
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_COMPONENTSPAGE_TEXT_TOP "选择快捷方式和 Markdown 打开方式。登记后仍需在 Windows 中确认默认应用。"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Fenlune 已安装"
!define MUI_FINISHPAGE_TEXT "安装版的数据保存在安装目录下的 data 文件夹。$\r$\n$\r$\n在「设置 → 文件管理」登记 .md 打开方式，再到 Windows 选择默认应用。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Fenlune.exe"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_FINISHPAGE_RUN_TEXT "启动 Fenlune"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "卸载此位置的 Fenlune，移除本次安装的程序、随附文档、快捷方式和打开方式登记。已修改的文档、data、个人文稿、图片和便携版数据都会保留。请先退出安装版。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Fenlune 已卸载"
!define MUI_FINISHPAGE_TEXT "已保留安装目录下的 data 文件夹。文稿、图片和便携版数据也保留在原位置。"
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"
SetFont "Microsoft YaHei UI" 9

Var Previous
Var Upgrade
Var Markdown
Var EngineCode
Var ErrorText

; 两版程序共用同一份可执行文件，辅助程序和临时快捷方式只解压到安装器的私有目录。
!macro Prepare
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=fenlune-setup.exe" "${BIN}\fenlune-setup.exe"
!macroend

!macro RunEngine operation options
  ClearErrors
  ExecWait '"$PLUGINSDIR\fenlune-setup.exe" ${operation} "$INSTDIR" "$SMPROGRAMS" "$DESKTOP" ${options}' $EngineCode
  ${If} ${Errors}
    StrCpy $EngineCode 1
  ${EndIf}
  ${If} $EngineCode != 0
    StrCpy $ErrorText "操作未完成，请检查路径和权限，关闭正在运行的安装版后重试。"
    ClearErrors
    FileOpen $0 "$PLUGINSDIR\reason.txt" r
    ${IfNot} ${Errors}
      FileReadUTF16LE $0 $ErrorText
      FileClose $0
    ${EndIf}
    DetailPrint "$ErrorText"
    MessageBox MB_OK|MB_ICONSTOP "$ErrorText" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

Section "Fenlune 主程序" Core
  SectionIn RO
  !insertmacro Prepare
  File "/oname=Fenlune.exe" "${BIN}\Fenlune.exe"
  File "/oname=使用说明.md" "${BIN}\使用说明.md"
  File "/oname=LICENSE" "${BIN}\LICENSE"
  File "/oname=NOTICE" "${BIN}\NOTICE"
  WriteUninstaller "$PLUGINSDIR\Uninstall Fenlune.exe"
  StrCpy $Markdown "omit"
  ; 快捷方式的工作目录应当是安装目录，不能指向会话结束后消失的临时目录。
  StrCpy $OUTDIR "$INSTDIR"
SectionEnd

!macro Link file
  ClearErrors
  CreateShortcut "$PLUGINSDIR\${file}" "$INSTDIR\Fenlune.exe" "" "$INSTDIR\Fenlune.exe" 0 SW_SHOWNORMAL "" "Fenlune"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "无法创建快捷方式，安装已停止。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

Section "开始菜单快捷方式" Start
  !insertmacro Link "start.lnk"
SectionEnd

Section /o "桌面快捷方式" Desktop
  !insertmacro Link "desktop.lnk"
SectionEnd

Section /o "添加到 .md 的打开方式" Association
  StrCpy $Markdown "register"
SectionEnd

Section -Deploy
  SetOutPath "$PLUGINSDIR"
  !insertmacro RunEngine "install" "$Markdown"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Core} "安装当前用户使用的 Fenlune。设置和恢复草稿保存在安装目录的 data 文件夹里。"
  !insertmacro MUI_DESCRIPTION_TEXT ${Start} "在当前用户的开始菜单添加 Fenlune。"
  !insertmacro MUI_DESCRIPTION_TEXT ${Desktop} "在当前用户的桌面添加 Fenlune。"
  !insertmacro MUI_DESCRIPTION_TEXT ${Association} "让 Fenlune 安装版出现在 Markdown 文稿的打开方式里。默认应用由你在 Windows 设置中选择。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "此安装包适用于 Windows x64。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $Previous HKCU "${RECORD}" "Executable"
  ${GetParameters} $0
  ${GetOptions} $0 "/FENLUNEUPDATE=" $Upgrade
  ${IfNot} ${Errors}
    ${If} $Upgrade != "${VERSION}"
    ${OrIf} $Previous == ""
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${Else}
    ClearErrors
  ${EndIf}
  ${If} $Previous != ""
    ${GetParent} "$Previous" $INSTDIR
    ReadRegStr $0 HKCU "${RECORD}" "StartHash"
    ${If} $0 == ""
      !insertmacro UnselectSection ${Start}
    ${EndIf}
    ReadRegStr $0 HKCU "${RECORD}" "DesktopHash"
    ${If} $0 != ""
      !insertmacro SelectSection ${Desktop}
    ${EndIf}
    ReadRegStr $0 HKCU "${CLASS}" "FenluneExecutable"
    ${If} $0 == $Previous
      !insertmacro SelectSection ${Association}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function ChooseLocation
  ${If} $Previous != ""
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  !insertmacro Prepare
  !insertmacro RunEngine "uninstall" ""
SectionEnd
