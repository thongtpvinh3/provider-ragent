## Quy trình cài đặt trên Windows

### 1. Yêu cầu hệ thống

- Windows 10/11 (64-bit).
- CPU hỗ trợ ảo hóa Intel VT-x hoặc AMD-V.
- Quyền ADmin
- Kết nối được tới Cloud Cockpit Control Plane.

### 2. Các thành phần cần thiết

- [VirtualBox](https://www.virtualbox.org/wiki/Downloads): Quản lý máy ảo.
- [QEMU](https://www.qemu.org/download/#windows): Quản lý ổ đĩa ảo.
- [Windows ADK](https://learn.microsoft.com/en-us/windows-hardware/get-started/adk-install): Cài đặt thành phần
  `Deployment Tools` để sử dụng `oscdimg`.

### 3. Build bộ cài đặt

Cài đặt môi trường build:

- [Rust](https://rust-lang.org/tools/install/).
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) với thành phần
  `Desktop development with C++`.

Mở PowerShell tại thư mục gốc của dự án:

```powershell
rustup target add x86_64-pc-windows-msvc
powershell -ExecutionPolicy Bypass -File .\installers\windows\build.ps1
```

Kết quả build:

```text
dist/windows/
├── provider-ragent-setup.exe
└── agent.json
```

### 4. Cài đặt Provider RAgent

Di chuyển đến thư mục chứa bộ cài:

```powershell
cd .\dist\windows
```

Cập nhật `agent.json` với các thông tin về Control Plane, Image Server, Prometheus, token xác thực và cấu hình tài
nguyên.

Chạy bộ cài:

```powershell
.\provider-ragent-setup.exe
```

Bộ cài tự động kiểm tra dependencies, chuẩn bị môi trường, triển khai Agent, đăng ký Task Scheduler và khởi động Agent.

### 5. Quản lý Provider RAgent

Kiểm tra trạng thái:

```powershell
Get-ScheduledTask -TaskName "ProviderRagent"
```

Khởi động:

```powershell
Start-ScheduledTask -TaskName "ProviderRagent"
```

Dừng:

```powershell
Stop-ScheduledTask -TaskName "ProviderRagent"
```

Theo dõi log:

```powershell
Get-Content "$env:ProgramFiles\ProviderRagent\logs\agent.log" -Tail 50 -Wait
```

Lưu ý:
- Agent tự động khởi động khi người dùng đăng nhập Windows.
- Máy cài đặt không cần Rust, Cargo hoặc mã nguồn.
- Không ghi đè lên bản cài đặt hiện có.
- Trạng thái Running không đồng nghĩa với Provider đã đăng ký thành công với Control Plane.

### 7. Gỡ cài đặt

Mở PowerShell với quyền Administrator bằng tài khoản đã cài đặt Agent.

Tại thư mục gốc của dự án, thực hiện:

```powershell
powershell -ExecutionPolicy Bypass -File .\installers\windows\uninstall-provider-ragent.ps1
```

Nhập `DELETE` để xác nhận gỡ cài đặt.

Script tự động thực hiện:

- Dừng Agent và các tiến trình liên quan.
- Xóa Scheduled Task và Windows Service nếu tồn tại.
- Hủy đăng ký các máy ảo do Agent quản lý.
- Xóa thư mục dữ liệu và thư mục cài đặt.
- Kiểm tra kết quả gỡ cài đặt.

Nếu không tìm thấy VBoxManage thì tự mình chỉ định đường dẫn:

```powershell
.\installers\windows\uninstall-provider-ragent.ps1 -VBoxManage "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe"
```

**Lưu ý:**
- Toàn bộ dữ liệu, ổ đĩa máy ảo, Golden Image, thông tin đăng ký và log sẽ bị xóa vĩnh viễn.