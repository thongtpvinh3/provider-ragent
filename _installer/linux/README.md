## Quy trình cài đặt trên Linux

### 1. Yêu cầu hệ thống

- Linux x86_64, sử dụng systemd.
- CPU hỗ trợ Intel VT-x hoặc AMD-V và đã bật ảo hóa.
- Quyền `sudo` và đủ tài nguyên theo cấu hình Provider.
- Kết nối được tới Control Plane, Image Server và Prometheus.

### 2. Cài đặt phần mềm phụ thuộc

#### 2.1. Ubuntu / Debian

```bash
sudo apt update
sudo apt install -y qemu-kvm qemu-utils libvirt-daemon-system libvirt-clients genisoimage
sudo systemctl enable --now libvirtd.service
```

#### 2.2. Fedora

```bash
sudo dnf install -y qemu-kvm qemu-img libvirt libvirt-client libvirt-daemon-config-network genisoimage
```

Nếu libvirt sử dụng Modular Daemons:

```bash
for driver in qemu network nodedev nwfilter secret storage interface; do
    sudo systemctl enable --now "virt${driver}d.socket"
done
```

Nếu sử dụng Monolithic Daemon, thay đoạn lệnh trên bằng:

```bash
sudo systemctl enable --now libvirtd.service
```

#### 2.3. Kiểm tra môi trường

```bash
ls -l /dev/kvm
virsh --version
qemu-img --version
genisoimage --version
sudo virsh -c qemu:///system list --all
sudo virsh -c qemu:///system net-list --all
```

Network `default` phải tồn tại và sử dụng NAT. Nếu chưa tồn tại và file XML mặc định có sẵn, thực hiện:

```bash
sudo virsh -c qemu:///system net-define /usr/share/libvirt/networks/default.xml
```

Nếu network chưa chạy, Installer sẽ tự kích hoạt và bật autostart.

## 3. Build bộ cài đặt

Chỉ thực hiện trên máy build. Cài [Rust](https://rust-lang.org/tools/install/) và công cụ biên dịch:

Ubuntu/Debian:

```bash
sudo apt install -y build-essential
```

Fedora:

```bash
sudo dnf install -y gcc gcc-c++ make glibc-devel
```

Tại thư mục gốc của dự án:

```bash
rustup target add x86_64-unknown-linux-gnu
bash installers/linux/build.sh
```

Kết quả build:

```text
dist/linux/
├── provider-ragent-setup
└── agent.json
```

## 4. Cài đặt Provider RAgent

```bash
cd dist/linux
vi agent.json
```

Cập nhật Control Plane, Image Server, Prometheus, token và cấu hình tài nguyên. Các trường dành cho Linux:

```json
{
  "data_dir": null,
  "vbox_manage": null,
  "qemu_img": null,
  "iso_generator": null,
  "guest_allow_host_loopback": false
}
```

Chạy bộ cài:

```bash
chmod +x provider-ragent-setup
sudo ./provider-ragent-setup
```

Bộ cài kiểm tra dependencies, chuẩn bị môi trường, triển khai Agent và đăng ký systemd service.

## 5. Quản lý Provider RAgent

```bash
sudo systemctl status provider-ragent
sudo systemctl start provider-ragent
sudo systemctl stop provider-ragent
sudo systemctl restart provider-ragent
```

Theo dõi log:

```bash
sudo journalctl -u provider-ragent -f -o cat
```

## 6. Lưu ý

- Agent tự khởi động cùng hệ điều hành và chạy bằng root.
- Máy cài đặt không cần Rust hoặc Cargo.
- Binary phải tương thích với phiên bản GLIBC trên máy đích.
- Không công khai `agent.json` chứa token xác thực.
- Thư mục dữ liệu mặc định là `/var/lib/libvirt/images/provider-ragent`; nếu cấu hình đường dẫn khác, thư mục cha phải
  tồn tại và thư mục dữ liệu chưa được tạo.
- Trên Fedora, giữ SELinux hoạt động; nếu VM gặp lỗi quyền truy cập, kiểm tra log AVC và security context của storage.
- Trạng thái Running không đồng nghĩa với Provider đã đăng ký thành công với Control Plane.

## 7. Gỡ cài đặt

Linux Installer hiện chưa có uninstaller (Sẽ bổ sung sau). Trước khi gỡ thủ công, dừng cấp phát VM, xử lý các VM do Provider quản lý và
sao lưu cấu hình cần giữ.

Kiểm tra danh sách VM:

```bash
sudo virsh -c qemu:///system list --all
```

Dừng Agent và xóa service:

```bash
sudo systemctl disable --now provider-ragent.service
sudo rm -f /etc/systemd/system/provider-ragent.service
sudo systemctl daemon-reload
sudo rm -rf /opt/provider-ragent
```

- Các lệnh trên xóa Agent và cấu hình, không xóa VM, Golden Image hoặc thư mục dữ liệu.
- Không gỡ KVM, QEMU, libvirt hoặc xóa network `default` vì có thể được hệ thống khác sử dụng.
- Nếu cài lại, Installer yêu cầu thư mục dữ liệu chưa tồn tại; cần xử lý hoặc sao lưu dữ liệu cũ trước, không tự động
  xóa.
- Không tự động xóa thông tin Provider trên Control Plane.

## Tham khảo

- [Ubuntu - Libvirt](https://ubuntu.com/server/docs/how-to/virtualisation/libvirt/)
- [Debian - KVM](https://wiki.debian.org/KVM)
- [Fedora - Libvirt](https://packages.fedoraproject.org/pkgs/libvirt/)
- [Libvirt - RPM Deployment Guidance](https://libvirt.org/kbase/rpm-deployment.html)
