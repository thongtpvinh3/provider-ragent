# Cloud Provider R-Agent

## Cấu trúc và ý nghĩa các module

### compute

* `mod.rs`: File này đóng vai trò public interface của package `compute`
* `model.rs`: File này chứa các cấu trúc dữ liệu của nghiệp vụ Compute.
* `repository.rs`: File này chịu trách nhiệm lưu trữ và truy xuất metadata của VM.
* `service.rs`: File này chứa thành phần chính của package compute, struct Agent và các nghiệp vụ quản lý VM. Chịu trách
  nhiệm điều phối các nghiệp vụ quản lý Virtual Machine
* `provisioning.rs`: File này
* `lifecycle.rs`: File này quản lý các thao tác làm thay đổi trạng thái hoạt động của VM

### host

Module này chỉ thu thập thông tin của máy vật lý đang chạy Agent, không thực hiện thao tác thay đổi VM

Dữ liệu trả về (Example):

```json
{
  "hostname": "fedora-server",
  "os": "Fedora Linux",
  "architecture": "x86_64",
  "hypervisor": "KVM",
  "cpu_cores": 16,
  "memory_total_mib": 32768,
  "memory_available_mib": 24576,
  "disk_total_bytes": 1000000000000,
  "disk_available_bytes": 650000000000
}
```

### storage

Module storage chịu trách nhiệm chịu trách nhiệm quản lý Virtual Disk và dung lượng lưu trữ được cung cấp cho các
Virtual Machine., không quản lý base image. Sử dụng qemu-img để chuyển đổi và mở rộng disk image. Không thay đổi dung
lượng disk đang được sử dụng bởi VM chạy.

Trên Linux, Agent giữ nguyên định dạng QCOW2. Trên Windows, Agent mở rộng disk ở định dạng QCOW2 trước rồi chuyển thành
VDI.

Sử dụng full copy thay vì backing file để các VM có thể hoạt động độc lập, kể cả khi base image bị xóa khỏi kho image.

Phạm vi nghiệp vụ:

* **Disk Provisioning**: Tạo virtual disk từ base image
* **Disk Conversion**: Chuyển đổi định dạng virtual disk
* **Disk Inspection**: Truy vấn thông tin virtual disk
* **Disk Expansion**: Mở rộng dung lượng disk khi cấp phát
* **Storage Capacity**: Tính toán dung lượng lưu trữ
* **Storage Validation**: Kiểm tra khả năng cấp phát disk
* **Storage Utilization**: Tính tỷ lệ dung lượng vật lý đã chiếm dụng
* **Disk Format**: Quản lý các định dạng virtual disk

#### Công thức 1: Chuyển đổi dung lượng

$$
Disk_{bytes}=Disk_{GiB}\times1024^3
$$

Ví dụ:

$$
20\times1024^3=21\,474\,836\,480\text{ Bytes}
$$

#### Công thức 2: Dung lượng cần thiết khi Provisioning

Đối với KVM:
$$
S_{required}=S_{requested}+S_{margin}
$$

Đối với VirtualBox:
$$
S_{required}=2(S_{requested}+S_{margin})
$$

Trong đó:

* $S_{requested}$: Dung lượng disk được yêu cầu
* $S_{margin}$: Dung lượng dự phòng, tạm chọn 64 MiB
* $S_{required}$: Dung lượng ước tính cần thiết khi xử lý disk

VirtualBox cần hệ số 2 vì trong quá trình chuyển đổi có thể đồng thời tồn tại hai file: `disk.qcow2` và `disk.vdi`

#### Công thức 3: Storage Utilization

$$
U_{storage}=\frac{S_{actual}}{S_{virtual}}\times100\%
$$

Tỷ lệ này có thể vượt 100% trong một số trường hợp do metadata hoặc snapshot, vì vậy không giới hạn cứng kết quả ở
100%.

### network

Package này chịu trách nhiệm quản lý kết nối mạng của các Virtual Machine được cấp phát trên Host

* Linux/KVM
    * KVM sử dụng mạng NAT do Libvirt quản lý.
    * Các VM được kết nối vào virtual bridge dùng chung, thường là `virbr0` đối với cấu hình mặc định.
    * Host thường có thể truy cập trực tiếp địa chỉ IP của VM trên mạng này, tùy theo routing và firewall.

* Windows/VirtualBox:
    * VirtualBox sử dụng Per-VM NAT theo thiết kế Hypervisor hiện tại.
    * Mỗi VM có một NAT engine riêng và có thể sử dụng cùng địa chỉ IP nội bộ mà không xung đột. Để Host truy cập dịch
      vụ bên trong VM, có thể sử dụng Port Forwarding

#### Công thức 1: Receive Throughput

$$
RX_{B/s}=\frac{RX_{current}-RX_{previous}}{\Delta t}
$$

#### Công thức 2: Transmit Throughput

$$
TX_{B/s}=\frac{TX_{current}-TX_{previous}}{\Delta t}
$$

#### Công thức 3: Chuyển Byte/s sang Mbps

$$
Throughput_{Mbps}=\frac{Throughput_{B/s}\times8}{10^6}
$$

#### Công thức 4: Network Bandwidth Utilization

Nếu biết tốc độ đường truyền tham chiếu:
$$
U_{network}=\frac{Throughput_{actual}}{Bandwidth_{link}}\times100\%
$$

### resource

Package `resource` chịu trách nhiệm tính toán, kiểm soát và quản lý tài nguyên được cấp phát cho các Virtual Machine
trên Host.

Package này tập trung phần lớn các công thức tính toán liên quan đến năng lực cung cấp tài nguyên của hệ thống Cloud
Computing

Phạm vi nghiệp vụ:

* **Resource Capacity**: Tính năng lực cung cấp tài nguyên
* **Resource Allocation**: Tính tổng tài nguyên đã cấp phát
* **Resource Availability**: Tính tài nguyên còn có thể cấp phát
* **Resource Reservation**: Quản lý tài nguyên dành riêng cho Host
* **Resource Overcommit**: Cấp phát tài nguyên logic vượt năng lực vật lý
* **Admission Control**: Quyết định yêu cầu cấp phát có hợp lệ không
* **Capacity Planning**: Tính số lượng VM tối đa có thể cung cấp
* **Resource Utilization**: Tính mức độ sử dụng CPU và RAM
* **Resource Policy**: Định nghĩa chính sách quản lý tài nguyên

Trước hết cần phải hiểu phân loại các tài nguyên:

* **Physical**: Năng lực tài nguyên vật lý
* **Reserved**: Tài nguyên dành riêng cho Host
* **Allocatable**: Tổng tài nguyên được phép cam kết cấp phát
* **Allocated**: Tài nguyên đã cam kết cấp phát cho VM
* **Available**: Tài nguyên còn có thể cam kết cấp phát
* **Requested**: Tài nguyên mà VM yêu cầu
* **Utilized**: Tài nguyên thực tế đang được sử dụng

Các chính sách quản lí tài nguyên

#### Resource Overcommit

Overcommit cho phép tổng tài nguyên logic đã cấp phát lớn hơn năng lực tài nguyên vật lý. Ví dụ:

```text
Host có 8 logical CPU:

8 logical CPU có thể cam kết cấp phát tổng cộng 16 vCPU, 
nhưng năng lực xử lý vật lý không tăng lên.
```

#### Resource Reservation

Một phần tài nguyên cần được giữ lại cho hệ điều hành Host và các tiến trình hệ thống. Ví dụ cấu hình policy tùy chỉnh:

```json
let policy = ResourcePolicy {
  cpu_overcommit: 2,
  reserved_logical_cpus: 2,
  reserved_memory_mib: 4096,
  reserved_disk_gib: 20,
  min_memory_mib: 512
};
```

Các công thức tài nguyên Capacity:

#### Công thức 1: Công thức CPU Capacity

$$
C_{allocatable}=(C_{total}-C_{reserved})\times R_{cpu}
$$

Trong đó:

* **C_{total}**: Tổng logical CPU
* **C_{reserved}**: CPU dành riêng cho Host
* **R_{cpu}**: CPU Overcommit Ratio
* **C_{allocatable}**: Tổng số vCPU được phép cấp phát

Ví dụ Host có 16 logical CPU, dành riêng 2 CPU, Overcommit Ratio bằng 2:
$$
C_{allocatable}=(16-2)\times2=28
$$

#### Công thức 2: Công thức Memory Capacity

$$
M_{allocatable}=M_{total}-M_{reserved}
$$

Tức là số memory có thể cung cấp khi nào cũng bằng memory thật trừ đi số mem dự phòng để host chạy

### Công thức 3: Công thức Storage Capacity

$$
S_{allocatable}=S_{pool}-S_{reserved}
$$

Tức là số disk có thể cung cấp khi nào cũng bằng disk thật trừ đi số disk dự phòng để host chạy

#### Công thức 4: Công thức CPU đang sử dụng

$$
\boxed{U_{cpu}= \frac{T_{cpu,current}-T_{cpu,previous}}{N_{vcpu}\times\Delta t}\times100\%}
$$

Trong đó:

* $T_{cpu,current}$: Tổng thời gian CPU tại thời điểm hiện tại
* $T_{cpu,previous}$: Tổng thời gian CPU tại thời điểm trước
* $N_{vcpu}$: Số vCPU được cấp phát
* $\Delta t$: Khoảng thời gian giữa hai lần đo

Ví dụ, VM có 4 vCPU, khoảng thời gian đo là 5 giây:
$$
U_{cpu}=\frac{5+4+3+3}{4\times5}\times100=75\%
$$

#### Công thức 5: Công thức Memory đang sử dụng

$$
\boxed{
U_{memory}=\frac{M_{used}}{M_{allocated}}\times100\%
}
$$

### image

package `image` chịu trách nhiệm quản lý kho Base Image của các Virtual Machine trên từng Host.

Base Image là một mẫu ổ đĩa chứa hệ điều hành và các thành phần được cài đặt sẵn. Khi người dùng yêu cầu tạo VM, Agent
sử dụng Base Image để tạo một virtual disk riêng cho VM đó.

Phạm vi nghiệp vụ:

* **Image Import**: Import image từ file trên Host
* **Image Repository**: Quản lý kho image cục bộ
* **Image Metadata**: Quản lý thông tin mô tả image
* **Image Inspection**: Kiểm tra định dạng và dung lượng
* **Image Validation**: Kiểm tra tính hợp lệ của image
* **Image Integrity**: Kiểm tra tính toàn vẹn bằng SHA-256
* **Image Management**: Create, Read, Update, Delete
* **Image Discovery**: Tìm kiếm và liệt kê image
* **Image Resolution**: Xác định đường dẫn tới Base Image

### cloudinit

package `cloudinit` chịu trách nhiệm tự động khởi tạo môi trường bên trong Virtual Machine sau khi VM được khởi động lần
đầu tiên.

Phạm vi nghiệp vụ:

* **Instance Initialization**: Khởi tạo cấu hình VM
* **Hostname Configuration**: Đặt hostname cho Guest OS
* **SSH Configuration**: Cấu hình SSH Public Key
* **User Management**: Sử dụng tài khoản mặc định của Cloud Image
* **Package Installation**: Tự động cài đặt phần mềm
* **Network Configuration**: Cấu hình DHCP bên trong VM
* **Filesystem Expansion**: Mở rộng root partition và filesystem
* **Monitoring Provisioning**: Cài đặt Prometheus Node Exporter
* **Metadata Generation**: Sinh thông tin định danh instance
* **Seed ISO Generation**:	Tạo ISO chứa cấu hình cloud-init
* **Configuration Validation**: Kiểm tra tính hợp lệ của cấu hình