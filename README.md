# 🧹 duster

[![CI](https://github.com/duong1521991/duster/actions/workflows/ci.yml/badge.svg)](https://github.com/duong1521991/duster/actions/workflows/ci.yml)

**Dọn ổ đĩa ngay trong terminal.** Giống "Clean My Mac" nhưng chạy trong terminal (TUI), viết bằng Rust.

duster quét một thư mục, cho bạn thấy **thư mục / file nào đang chiếm nhiều dung lượng nhất**,
tự tìm **rác có thể xóa an toàn** (cache, `node_modules`, build output, dữ liệu Xcode, thùng rác…)
và cho bạn **xóa ngay trong giao diện**: không cần nhớ lệnh `du`, `find`, `rm`.

![Browse](docs/screenshots/1-browse.png)

---

## Mục lục

- [Tính năng](#tính-năng)
- [Cài đặt](#cài-đặt)
- [Bắt đầu nhanh (5 phút)](#bắt-đầu-nhanh-5-phút)
- [Hướng dẫn sử dụng chi tiết](#hướng-dẫn-sử-dụng-chi-tiết)
  - [Giao diện](#giao-diện)
  - [Tab 1: Browse, duyệt thư mục](#tab-1-browse--duyệt-thư-mục)
  - [Tab 2: Junk, rác có thể xóa](#tab-2-junk--rác-có-thể-xóa)
  - [Tab 3: Large files, file lớn nhất](#tab-3-large-files--file-lớn-nhất)
  - [Đánh dấu và xóa](#đánh-dấu-và-xóa)
- [Tùy chọn dòng lệnh](#tùy-chọn-dòng-lệnh)
- [Bảng phím tắt](#bảng-phím-tắt)
- [duster coi những gì là "rác"?](#duster-coi-những-gì-là-rác)
- [An toàn khi xóa](#an-toàn-khi-xóa)
- [Câu hỏi thường gặp / xử lý sự cố](#câu-hỏi-thường-gặp--xử-lý-sự-cố)
- [Gỡ cài đặt](#gỡ-cài-đặt)
- [Phát triển](#phát-triển)

---

## Tính năng

| | |
|---|---|
| 📂 **Browse** | Duyệt cây thư mục, mục nặng nhất nằm trên cùng, có % và thanh màu so với thư mục cha. |
| 🗑️ **Junk** | Tự nhận diện cache, `node_modules`, build output, dữ liệu Xcode, log, thùng rác… chia theo nhóm, có tổng dung lượng từng nhóm. |
| 📄 **Large files** | Top 300 file lớn nhất trong toàn bộ thư mục đã quét. |
| ✅ **Xóa an toàn** | Đánh dấu nhiều mục ở bất kỳ tab nào → xác nhận → **chuyển vào Thùng rác** (khôi phục được) hoặc **xóa vĩnh viễn**. |
| 🧪 **Dry-run** | `--dry-run`: chạy thử, không bao giờ xóa gì. |
| ⚡ **Nhanh** | Quét song song trên mọi CPU core; ~200.000 file trong chưa tới 1 giây (khi đĩa đã có cache). |
| 📏 **Chính xác** | Đo dung lượng **thực trên đĩa** như `du` (không phải kích thước "logic"), không đếm trùng hard link, không đi theo symlink. |
| 💽 **Thanh trạng thái** | Dung lượng ổ đĩa đang dùng / còn trống và RAM, cập nhật trực tiếp. |

---

## Cài đặt

### 1. Cài Rust (nếu chưa có)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Mở terminal mới rồi kiểm tra: `cargo --version` (cần Rust **1.88** trở lên).

### 2. Cài duster

**Cách A: cài thẳng từ GitHub** (dễ nhất):

```bash
cargo install --git https://github.com/duong1521991/duster
```

**Cách B: clone về rồi cài:**

```bash
git clone https://github.com/duong1521991/duster
cd duster
cargo install --path .
```

**Cách C: tải binary dựng sẵn** ở trang [Releases](https://github.com/duong1521991/duster/releases)
(có khi repo đã có tag `v*`), giải nén rồi chép `duster` vào một thư mục trong `PATH`, ví dụ `/usr/local/bin`.
Trên macOS lần đầu chạy nếu bị chặn: `xattr -d com.apple.quarantine ./duster`.

Binary được cài vào `~/.cargo/bin/duster`. Thử ngay:

```bash
duster --version
```

> **macOS:** để duster đọc được toàn bộ `~/Library` (nơi chứa nhiều cache nhất), cấp quyền
> **Full Disk Access** cho app terminal bạn dùng (Terminal, iTerm2, Warp…):
> *System Settings → Privacy & Security → Full Disk Access → bật cho app terminal*, rồi mở lại terminal.

---

## Bắt đầu nhanh (5 phút)

```bash
duster
```

1. duster quét thư mục **home** của bạn và hiện tiến độ (số file, dung lượng, tốc độ).
2. Quét xong, bạn ở tab **Browse**: các thư mục nặng nhất nằm trên cùng. Dùng `↑ ↓` để chọn,
   `Enter` để vào trong, `←` để quay ra.
3. Bấm `2` để sang tab **Junk**. Cột trái là các nhóm rác kèm tổng dung lượng.
4. Bấm `Enter` để vào danh sách, `Space` để đánh dấu từng mục (hoặc `a` để đánh dấu tất cả).
5. Bấm `d`. Một hộp xác nhận hiện ra liệt kê những gì sắp xóa:
   - `y`: chuyển vào **Thùng rác** (an toàn, khôi phục được),
   - `D` (Shift + d): **xóa vĩnh viễn**, giải phóng dung lượng ngay,
   - `n`: hủy.
6. Bấm `q` để thoát.

> 💡 Muốn thử mà không sợ mất gì? Chạy `duster --dry-run`, hoặc `make demo` để tạo một thư mục rác giả rồi tập dọn trên đó.

---

## Hướng dẫn sử dụng chi tiết

### Giao diện

```
╭ 🧹 duster /Users/me ──────────────────────────╮  ← thư mục đang quét
│ ████████ Disk /  206 GB / 252 GB (82%, 46 GB free)  ← ổ đĩa chứa thư mục này
│ ██       RAM  6.5 GB / 16 GB                  │  ← bộ nhớ RAM
╰───────────────────────────────────────────────╯
  1 Browse │ 2 Junk (6.3 GB) │ 3 Large files      ← tab (số trong ngoặc = tổng rác tìm được)
╭ ... nội dung tab ... ─────────────────────────╮
╰───────────────────────────────────────────────╯
 ↑↓ move  ⏎ open  ← back  Space mark …           ← gợi ý phím
 ● 3 marked (2.7 GB)  freed 1.2 GB  in Trash 400 MB  Deleted 2 item(s)…   ← trạng thái
```

Dòng trạng thái cuối cùng cho biết:

- **● N marked (X)**: số mục đang đánh dấu và tổng dung lượng của chúng.
- **freed X**: tổng dung lượng đã **xóa vĩnh viễn** trong phiên này (thực sự được giải phóng).
- **in Trash X**: tổng dung lượng đã **chuyển vào Thùng rác** (chưa giải phóng tới khi bạn dọn Thùng rác).
- Kết quả thao tác gần nhất (hoặc lỗi nếu có).

### Tab 1: Browse, duyệt thư mục

Mỗi dòng gồm: dấu đánh dấu `●`, **dung lượng**, **% so với thư mục cha**, **thanh tỷ lệ**, **tên**
(thư mục có dấu `/`) và **số file** bên trong.

Màu sắc theo % chiếm dụng: 🔴 ≥ 50% · 🟠 ≥ 20% · 🟡 ≥ 5% · 🟢 < 5%.

- `Enter` / `→` / `l`: vào thư mục. `←` / `h` / `Backspace` / `Esc`: quay ra (con trỏ quay về thư mục vừa thoát).
- `s`: đổi sắp xếp giữa **dung lượng** và **tên**.
- `o`: mở vị trí đó trong Finder (macOS) / trình quản lý file (Linux).
- `[no access]`: thư mục không đọc được (thiếu quyền), dung lượng của nó không được tính.

![Browse code](docs/screenshots/2-browse-code.png)

### Tab 2: Junk, rác có thể xóa

![Junk](docs/screenshots/3-junk.png)

- **Cột trái: Categories.** "All junk" và từng nhóm, với tổng dung lượng và số mục.
  Dùng `↑ ↓` để lọc theo nhóm. Khung **Info** bên dưới giải thích nhóm đó là gì, xóa có ảnh hưởng gì.
- **Cột phải: danh sách mục.** Bấm `Enter` / `→` để chuyển sang cột này, `←` để quay lại cột nhóm.
- `Space` để đánh dấu, `a` để đánh dấu tất cả mục trong nhóm đang xem.
- `f` (hoặc `Enter` khi đang ở cột phải): nhảy tới mục đó trong tab Browse để xem kỹ bên trong trước khi xóa.

Xem danh sách đầy đủ ở phần [duster coi những gì là "rác"?](#duster-coi-những-gì-là-rác).

### Tab 3: Large files, file lớn nhất

![Large files](docs/screenshots/6-large.png)

300 file lớn nhất trong toàn bộ cây: video cũ, file `.iso`/`.dmg` đã cài xong, file backup, model ML…
Đánh dấu bằng `Space` và xóa như bình thường; `f` / `Enter` để xem file đó nằm trong thư mục nào.

### Đánh dấu và xóa

![Confirm](docs/screenshots/5-confirm.png)

1. **Đánh dấu** bằng `Space` ở bất kỳ tab nào. Dấu đánh dấu được giữ khi chuyển tab, nên bạn có thể
   đánh dấu vài mục ở Junk, thêm vài file ở Large files, rồi xóa một lần.
   - `a`: đánh dấu / bỏ đánh dấu tất cả mục đang hiển thị.
   - `u` hoặc `Esc`: bỏ toàn bộ đánh dấu.
2. **Bấm `d`** (hoặc `Delete`). Nếu không có gì được đánh dấu, duster xóa **mục đang chọn**.
3. **Xác nhận** trong hộp thoại (liệt kê tối đa 8 mục đầu và tổng dung lượng):

   | Phím | Hành động |
   |---|---|
   | `y` / `Enter` / `t` | Chuyển vào **Thùng rác** (macOS Trash / Linux `~/.local/share/Trash`). Khôi phục được. |
   | `D` (Shift + d) | **Xóa vĩnh viễn**. Giải phóng dung lượng ngay, **không khôi phục được**. |
   | `n` / `Esc` | Hủy. |

4. Sau khi xóa, cây thư mục, danh sách Junk và Large files được **cập nhật ngay**, không cần quét lại.
   Bấm `r` nếu muốn quét lại từ đầu (ví dụ sau khi bạn thay đổi file bên ngoài).

---

## Tùy chọn dòng lệnh

```
duster [OPTIONS] [PATH]
```

| Tùy chọn | Ý nghĩa |
|---|---|
| `PATH` | Thư mục cần quét. Mặc định: thư mục home (`$HOME`). |
| `-x`, `--one-file-system` | Không đi sang ổ đĩa / mount khác (như `du -x`). Nên dùng khi quét `/`. |
| `-n`, `--dry-run` | Chế độ thử: mọi thao tác xóa chỉ được mô phỏng, không file nào bị đụng tới. |
| `-h`, `--help` | Trợ giúp. |
| `-V`, `--version` | Phiên bản. |

Ví dụ:

```bash
duster                     # quét home
duster ~/code              # chỉ quét thư mục code: tìm node_modules / target cũ
duster ~/Library           # macOS: xem cache, dữ liệu app, Xcode
duster -x /                # cả ổ hệ thống, không sang ổ ngoài
sudo duster -x /           # cả ổ, kể cả thư mục chỉ root đọc được (cẩn thận khi xóa!)
duster --dry-run ~         # chỉ xem, không xóa
```

---

## Bảng phím tắt

Bấm `?` trong app để xem bảng này.

| Phím | Chức năng |
|---|---|
| `↑` `↓` / `j` `k` | Di chuyển lên / xuống |
| `PgUp` `PgDn` | Nhảy 15 dòng |
| `g` `G` / `Home` `End` | Lên đầu / xuống cuối danh sách |
| `Enter` `→` `l` | Mở thư mục · (Junk/Large) xem mục trong cây |
| `←` `h` `Backspace` | Lên thư mục cha · (Junk) quay lại cột nhóm |
| `1` `2` `3` / `Tab` | Chuyển tab Browse / Junk / Large files |
| `Space` | Đánh dấu / bỏ đánh dấu |
| `a` | Đánh dấu / bỏ đánh dấu tất cả mục đang hiển thị |
| `u` | Bỏ mọi đánh dấu |
| `Esc` | Bỏ đánh dấu (nếu có) · nếu không: lên thư mục cha |
| `d` / `Delete` | Xóa các mục đã đánh dấu (hoặc mục đang chọn) |
| `y` / `D` / `n` | (trong hộp xác nhận) Thùng rác / Xóa vĩnh viễn / Hủy |
| `f` | (Junk/Large) Tìm mục trong tab Browse |
| `s` | Sắp xếp theo dung lượng ↔ tên |
| `o` | Mở trong Finder / trình quản lý file |
| `r` | Quét lại |
| `?` | Trợ giúp |
| `q` / `Ctrl-C` | Thoát (khi đang quét: `q`/`Esc` dừng quét và xem kết quả một phần) |

---

## duster coi những gì là "rác"?

Chỉ những thứ **tự tạo lại được**. duster **không bao giờ tự xóa**, bạn luôn phải đánh dấu và xác nhận.

| Nhóm | Ví dụ thư mục được nhận diện | Xóa thì sao? |
|---|---|---|
| **App caches** | `~/.cache`, `~/Library/Caches`, `.cache` trong project | App tự tạo lại cache. Nên đóng app trước khi xóa. |
| **Package manager caches** | `~/.npm/_cacache`, `~/.cargo/registry`, `~/.cargo/git`, `~/.gradle/caches`, `~/.gradle/wrapper`, `~/.m2/repository`, `~/go/pkg/mod`, `.pnpm-store`, `~/.yarn/cache`, `~/.bun/install`, `~/.cocoapods/repos`, `Library/Caches/{Homebrew,Yarn,pip,pnpm,CocoaPods}` | Package sẽ được tải lại khi cần (lần build sau chậm hơn). |
| **node_modules** | mọi thư mục `node_modules` (không tính lồng nhau) | Chạy lại `npm install` / `pnpm i` / `yarn`. |
| **Build outputs** | `target/` (chỉ khi cạnh đó có `Cargo.toml`), `build/` (khi có `build.gradle`, `CMakeLists.txt`, `pubspec.yaml`), `.gradle/` của project, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.parcel-cache`, `.angular`, `.dart_tool`, `DerivedData` | Build lại lần sau. |
| **Python caches** | `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.tox`, `.nox` | Python tự tạo lại. |
| **Xcode data** | `~/Library/Developer/Xcode/{DerivedData, iOS DeviceSupport, watchOS DeviceSupport, Archives}`, `CoreSimulator/Caches` | Xcode build lại. ⚠️ `Archives` chứa bản build đã archive để nộp App Store, nên kiểm tra trước. |
| **Logs** | `~/Library/Logs` | Chỉ là file log. |
| **Trash** | `~/.Trash`, `.Trashes`, `~/.local/share/Trash` | Những thứ đã nằm trong thùng rác. Xóa ở đây (bằng `D`) mới thực sự giải phóng dung lượng. |

Những thứ **không** bị coi là rác: thư mục `target/` hay `build/` không có file dự án đi kèm, `venv`,
`dist`, tài liệu, ảnh, video… (video/ảnh lớn sẽ hiện ở tab Large files để bạn tự quyết).

---

## An toàn khi xóa

- **Luôn hỏi xác nhận**, liệt kê rõ những gì sẽ xóa và tổng dung lượng.
- **Mặc định là Thùng rác** (`y`/`Enter`), khôi phục được. Muốn xóa vĩnh viễn phải bấm **Shift + D**.
- Không thể xóa chính thư mục gốc đang quét.
- Nếu đánh dấu cả thư mục cha lẫn con, chỉ thư mục cha được xóa (không xóa trùng).
- **Không đi theo symlink**: xóa một symlink chỉ xóa cái link, không đụng tới thư mục nó trỏ tới.
- Mục nào xóa thất bại (thiếu quyền, file đang bị khóa…) sẽ được báo lỗi ở thanh trạng thái và vẫn được giữ nguyên.
- `--dry-run` cho phép tập dượt toàn bộ quy trình mà không xóa gì.

---

## Câu hỏi thường gặp / xử lý sự cố

**Đã xóa mà dung lượng ổ đĩa không giảm?**
Bạn đã chọn "Move to Trash" (`y`). File chỉ được chuyển vào Thùng rác. Hãy dọn Thùng rác (Finder → Empty Trash),
hoặc trong duster vào tab Junk → nhóm **Trash** → đánh dấu → `d` → `D`. Lần sau dùng `D` nếu chắc chắn.
Ngoài ra trên macOS, APFS snapshot của Time Machine có thể giữ dung lượng thêm một thời gian:
`tmutil listlocalsnapshots /`.

**Nhiều thư mục hiện `[no access]` / thiếu dung lượng trong `~/Library`?**
macOS chặn truy cập. Cấp **Full Disk Access** cho app terminal (xem phần [Cài đặt](#cài-đặt)), rồi khởi động lại terminal.
Với thư mục hệ thống trên Linux/macOS, chạy `sudo duster -x /`.

**Số liệu khác với Finder / "Get Info"?**
duster đo dung lượng thực chiếm trên đĩa (giống `du`), Finder thường hiện kích thước logic. File nén/sparse
và file nhỏ hơn 1 block sẽ chênh lệch; hard link chỉ được tính một lần.

**Quét `/` mất lâu hoặc vào cả ổ ngoài / ổ mạng?**
Dùng `-x` để chỉ quét trong một ổ. Khi đang quét, bấm `q` để dừng và duyệt kết quả một phần.

**Màu sắc / ký tự hiển thị lỗi?**
Dùng terminal hỗ trợ Unicode và 256 màu (iTerm2, WezTerm, Alacritty, Kitty, Terminal.app đều được).
Cửa sổ nên rộng ít nhất ~100 cột.

**macOS hỏi "Terminal wants to control Finder"?**
duster chuyển file vào Thùng rác thông qua Finder (để "Put Back" hoạt động). Bấm **OK** một lần là xong.
Nếu lỡ từ chối: *System Settings → Privacy & Security → Automation → bật Finder cho app terminal*.

**Lỡ xóa nhầm?**
Nếu dùng `y`, mở Thùng rác và "Put Back". Nếu đã xóa vĩnh viễn bằng `D` thì chỉ còn cách khôi phục từ backup
(Time Machine…).

---

## Gỡ cài đặt

```bash
cargo uninstall duster
```

duster không tạo file cấu hình hay dữ liệu nào khác.

---

## Phát triển

```bash
git clone https://github.com/duong1521991/duster && cd duster
cargo run -- ~/code        # chạy bản debug
make test                  # chạy toàn bộ test
make lint                  # rustfmt --check + clippy -D warnings
make demo                  # tạo /tmp/duster-demo đầy rác giả và mở bằng --dry-run
make release               # binary tối ưu: target/release/duster
```

Cấu trúc mã nguồn:

```
src/
  main.rs     CLI (clap), khởi tạo terminal, vòng lặp sự kiện
  scanner.rs  quét song song (rayon), cây dung lượng, xóa node và cập nhật kích thước lên các cấp cha
  junk.rs     luật nhận diện rác, top file lớn nhất
  app.rs      trạng thái app, xử lý phím, luồng quét / xóa chạy nền
  ui.rs       giao diện (ratatui)
```

Test (`cargo test`) gồm unit test cho scanner và luật nhận diện rác, cùng test end-to-end: dựng `App` thật trên
thư mục tạm, giả lập bấm phím và kiểm tra file trên đĩa (xóa vĩnh viễn, hủy, dry-run, đánh dấu cha + con,
symlink, hard link, quét lại, dừng quét…).

Môi trường dev đi kèm:

- `rust-toolchain.toml`: stable + rustfmt + clippy.
- `.devcontainer/`: mở bằng VS Code Dev Containers hoặc GitHub Codespaces là có sẵn môi trường.
- `.github/workflows/ci.yml`: fmt + clippy + test trên Linux và macOS cho mọi push / PR.
  Push tag dạng `v0.1.0` sẽ tự build binary macOS (arm64, x86_64) + Linux và đính kèm vào GitHub Release:

  ```bash
  git tag v0.1.0 && git push origin v0.1.0
  ```

## License

[MIT](LICENSE)
