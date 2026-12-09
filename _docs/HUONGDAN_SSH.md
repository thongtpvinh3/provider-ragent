## Hướng dẫn SSH vào VM được cấp

Hệ thống sử dụng `tailcat` (Xem thêm: https://github.com/tailscale/tailcat) để SSH vào các máy ảo được cung cấp

Khi khởi tạo máy ảo, phải truyền một tham số là `guest_tailcat.client_public_key`. ta gọi giá trị này là `node:xxx`

### Cài đặt tailcat

#### Windows

```powershell
cd "$HOME"
curl.exe -fL https://github.com/tailscale/tailcat/releases/download/v0.8.0/tailcat_0.8.0_windows_amd64.zip -o tailcat.zip
Expand-Archive tailcat.zip -DestinationPath tailcat
cd tailcat
.\tailcat.exe genkey --client --key=client-default # Lệnh này sẽ sinh ra `node.xxx`, lấy cái này đưa vào request
```

#### Linux

* Truy cập trang chủ tailcat và tải bản cài phù hợp (https://github.com/tailscale/tailcat/releases)
    * Debian base (Ubuntu, Debian, Mint,...): tải file .deb:
      `wget https://github.com/tailscale/tailcat/releases/download/v0.8.0/tailcat_0.8.0_linux_amd64.deb`
    * RPM base (Fedora, Cent, Oracle Linux, ...): tải file .rpm:
      `wget https://github.com/tailscale/tailcat/releases/download/v0.8.0/tailcat_0.8.0_linux_amd64.rpm`

* Debian base:

```shell
sudo apt install ./tailcat_0.8.0_linux_amd64.deb -y
sudo apt install openssh-client -y
tailcat version

tailcat genkey --client --key=client-default # Lệnh này sẽ sinh ra `node.xxx`, lấy cái này đưa vào request
```

* RPM base:
```shell
sudo dnf install ./tailcat_0.8.0_linux_amd64.rpm -y
sudo dnf install openssh-clients -y
tailcat version

tailcat genkey --client --key=client-default # Lệnh này sẽ sinh ra `node.xxx`, lấy cái này đưa vào request
```

### Lấy địa chỉ sau khi tạo máy ảo được cloud cockpit trả về

* API: `GET http://127.0.0.1:18080/api/v1/mock/remote_access` (Ví dụ)
* Ta được kết quả dạng: `tcpYYY`
* Copy giá trị addre này của VM cần truy cập

### Khởi tạo Tailcat Tunnel và SSH vào VM

Mở Terminal 1:
```shell
# Windows
cd "$HOME/tailcat"
.\tailcat.exe forward "tcpYYY" <port-dki>:22

# Linux
tailcat forward "tcpYYY" <port-dki>:22
```

Mở Terminal 2:
```shell
ssh -i ~/.ssh/cloud-cockpit -o IdentitiesOnly=yes -p <port-dki> <username-macdinh-os>@127.0.0.1
```