# 🧹 duster

**Dọn ổ đĩa ngay trong terminal**, kiểu "Clean My Mac" phiên bản TUI, viết bằng Rust.
Quét một thư mục, cho bạn thấy thư mục/file nào nặng nhất, tự tìm rác (cache, `node_modules`,
build output…) rồi xóa ngay từ giao diện.

![Browse](docs/screenshots/1-browse.png)

<details>
<summary>Thêm ảnh chụp (Junk, xác nhận xóa, Large files, trợ giúp)</summary>

**Junk – rác được nhận diện theo nhóm**
![Junk](docs/screenshots/3-junk.png)

**Đánh dấu nhiều mục rồi xóa**
![Confirm](docs/screenshots/5-confirm.png)

**Đi vào thư mục con**
![Browse code](docs/screenshots/2-browse-code.png)

**Top file lớn nhất**
![Large files](docs/screenshots/6-large.png)

**Trợ giúp phím tắt**
![Help](docs/screenshots/7-help.png)

</details>

## Tính năng

- **Browse** – duyệt cây thư mục, sắp xếp theo dung lượng, có thanh % so với thư mục cha.
- **Junk** – tự nhận diện dữ liệu có thể tạo lại, chia theo nhóm:
  App caches (`~/.cache`, `~/Library/Caches`), package caches (npm, cargo, gradle, maven, go, pnpm, yarn…),
  `node_modules`, build outputs (`target/` của Rust khi có `Cargo.toml`, gradle `build/`, `.next`, …),
  Python caches, Xcode (DerivedData, DeviceSupport, Archives), Logs, Trash.
- **Large files** – top 300 file lớn nhất trong toàn bộ cây.
- **Xóa an toàn** – đánh dấu nhiều mục ở bất kỳ tab nào, xác nhận trước khi xóa:
  `y` chuyển vào Thùng rác (khôi phục được) hoặc `D` xóa vĩnh viễn (giải phóng ngay).
- Đo **dung lượng thực trên đĩa** (blocks, giống `du`), không đếm trùng hard link, không đi theo symlink.
- Quét **song song** (rayon), xem tiến độ trực tiếp, có thể dừng giữa chừng và duyệt kết quả một phần.
- Thanh trạng thái ổ đĩa + RAM.
- `--dry-run` để thử mà không xóa gì.

## Cài đặt

Cần Rust ≥ 1.88 (`curl https://sh.rustup.rs -sSf | sh`).

```bash
cargo install --path .
```

Hoặc build thủ công: `cargo build --release` → `target/release/duster`.

## Sử dụng

```bash
duster              # quét thư mục home
duster ~/code       # quét thư mục chỉ định
duster -x /         # quét cả ổ, không đi sang ổ/mount khác
duster --dry-run ~  # chỉ xem, không xóa thật
```

| Phím | Chức năng |
|---|---|
| `↑ ↓` / `j k` | Di chuyển |
| `Enter` `→` `l` | Mở thư mục (tab Junk/Large: nhảy tới vị trí trong cây) |
| `←` `h` `Backspace` | Lên thư mục cha |
| `1` `2` `3` / `Tab` | Đổi tab |
| `Space` | Đánh dấu / bỏ đánh dấu |
| `a` | Đánh dấu tất cả mục đang hiển thị |
| `u` / `Esc` | Bỏ mọi đánh dấu |
| `d` / `Del` | Xóa mục đã đánh dấu (hoặc mục đang chọn) |
| `s` | Sắp xếp theo dung lượng / tên |
| `o` | Mở trong Finder / trình quản lý file |
| `f` | Tìm mục Junk/Large trong cây |
| `r` | Quét lại |
| `?` | Trợ giúp |
| `q` | Thoát |

> 💡 Chuyển vào Thùng rác **chưa** giải phóng dung lượng cho tới khi bạn dọn Thùng rác.
> Mẹo: quét `~` rồi vào tab Junk → nhóm *Trash* để xóa vĩnh viễn những gì đã nằm trong thùng rác.

> ⚠️ Trên macOS, để quét được `~/Library` đầy đủ, cấp quyền **Full Disk Access** cho app terminal
> (System Settings → Privacy & Security → Full Disk Access).

## Phát triển

```bash
make test      # chạy test
make lint      # rustfmt + clippy (-D warnings)
make demo      # tạo thư mục rác giả ở /tmp/duster-demo và mở bằng --dry-run
```

Cấu trúc:

```
src/
  main.rs     CLI (clap), vòng lặp sự kiện
  scanner.rs  quét song song, cây dung lượng, xóa node & cập nhật kích thước
  junk.rs     luật nhận diện rác, top file lớn
  app.rs      trạng thái, xử lý phím, luồng xóa nền
  ui.rs       giao diện ratatui
```

Môi trường dev đi kèm: `rust-toolchain.toml` (stable + rustfmt + clippy), `.devcontainer/`
(VS Code / Codespaces), GitHub Actions `ci.yml` (fmt, clippy, test trên Linux + macOS; push tag `v*`
sẽ build binary macOS arm64/x86_64 + Linux và đính kèm vào GitHub Release).

## License

MIT
