# Cloud Provider R-Agent

## Tổng thể kiến trúc Agent

Provider RAgent được thiết kế theo kiến trúc module hóa (Modular Architecture), trong đó mỗi package đảm nhận một nhóm
nghiệp vụ riêng biệt và phối hợp với các package khác thông qua những interface được định nghĩa.

```mermaid
flowchart TD
    CLI["CLI"]

    subgraph Agent["Provider RAgent"]
        BOOT["Bootstrap"]
        C["Compute"]
        P["Provisioning"]

        H["Host"]
        R["Resource"]
        I["Image"]
        S["Storage"]
        N["Network"]
        CI["Cloud-init"]

        HV["Hypervisor"]
        VB["VirtualBox Driver"]
        KVM["KVM Driver"]
        CMD["Command"]

        BOOT -.-> C

        P --> C
        P --> S
        P --> CI
        P --> N
        P --> HV

        C --> H
        C --> R
        C --> I
        C --> N
        C --> S
        C --> HV

        H --> HV
        N --> HV

        HV --> VB
        HV --> KVM

        S --> CMD
        VB --> CMD
        KVM --> CMD
    end

    CLI --> BOOT
    CLI --> C
    CLI --> P

    FS["File Server"] -->|Base Images| I

    I --> REPO[("Image Repository")]
    REPO -.-> S

    C --> DB[("VM Repository")]

    S --> DISK["Virtual Disk"]
    CI --> ISO["Seed ISO"]

    CMD --> TOOLS["qemu-img / VBoxManage / virsh"]

    VB --> VM["Virtual Machines"]
    KVM --> VM

    DISK -.-> VM
    ISO -.-> VM

    VM --> OS["Ubuntu / Debian"]
    OS --> METRICS["Node Exporter"]

    classDef core fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
    classDef service fill:#ccfbf1,stroke:#0d9488,color:#134e4a
    classDef hypervisor fill:#ede9fe,stroke:#7c3aed,color:#4c1d95
    classDef data fill:#fef3c7,stroke:#d97706,color:#78350f

    class C,P core
    class H,R,I,S,N,CI service
    class HV,VB,KVM,CMD hypervisor
    class DB,REPO,DISK,ISO data
```

## Cấu trúc và ý nghĩa các module

### Package `compute` - Quản lý máy ảo trên Provider Host

Package `compute` này là thành phần quản lý và điều phối các hoạt động liên quan đến máy ảo trên một Provider Host.

Package này cung cấp một interface thống nhất để quản lý máy ảo mà không yêu cầu các thành phần bên ngoài phải biết Host
đang sử dụng VirtualBox trên Windows hay KVM trên Linux

Có thể hiểu đơn giản là `compute` là bộ phận quản lý máy ảo, còn `hypervisor` là bộ phận trực tiếp thực hiện các thao
tác ảo hóa.

Ví dụ, khi nhận được yêu cầu khởi động máy ảo, compute sẽ kiểm tra máy ảo có tồn tại hay không, đã hoàn thành quá trình
cấp phát hay chưa và trạng thái hiện tại có cho phép khởi động hay không. Nếu tất cả điều kiện đều hợp lệ, yêu cầu mới
được chuyển xuống Hypervisor để thực thi.

Cấu trúc package như sau: (Muốn biết chi tiết thì đi vào source của từng file mà đọc comment)

```text
compute/
├── mod.rs
├── model.rs
├── service.rs
├── repository.rs
├── lifecycle.rs
├── config.rs
├── image.rs
├── network.rs
└── tests.rs
```

* `mod.rs`: File này đóng vai trò khai báo các module thành phần bên trong compute và xác định những thành phần được
  phép sử dụng từ bên ngoài package.

* `model.rs`: File này định nghĩa các cấu trúc dữ liệu được sử dụng trong quá trình quản lý máy ảo.

* `service.rs`: File này chứa trung tâm của package compute, định nghĩa đối tượng Agent
    * Agent tập hợp các thành phần cần thiết để quản lý máy ảo, bao gồm thư mục dữ liệu, Hypervisor Driver, kho lưu trữ
      thông tin máy ảo và dịch vụ quản lý Image.
    * Các nhóm chức năng của service:
        * Nhóm chức năng khởi tạo: `open()`, `open_with_driver()`, `root()`, `images_dir()`
        * Nhóm chức năng truy vấn: `get()`, `list()`
        * Nhóm chức năng quản lý tài nguyên: `reserved()`, `resource_info()`, `check_resources()`
        * Nhóm chức năng thay đổi máy ảo: `update()`, `delete()`

* `repository.rs`: File này chịu trách nhiệm lưu trữ và truy xuất thông tin của các máy ảo trên hệ thống file của Host.
  Thay vì sử dụng một hệ quản trị cơ sở dữ liệu riêng, Agent sử dụng file JSON để lưu thông tin cấu hình của từng máy ảo
    * Mỗi máy ảo có một thư mục riêng được định danh bằng UUID. Thư mục này cũng là nơi các thành phần provisioning lưu
      ổ đĩa ảo, Seed ISO và dữ liệu liên quan.
    * Ví dụ lưu trữ:
      ```text
        data/
        └── instances/
        ├── VM_UUID_1/
        │   └── record.json
        ├── VM_UUID_2/
        │   └── record.json
        └── VM_UUID_3/
        └── record.json
      ```

* `lifecycle.rs`: File này chịu trách nhiệm điều khiển quá trình khởi động và dừng máy ảo, Hai chức năng chính bao gồm
  `start()` và `stop()`

* `config.rs`: File này chịu trách nhiệm đọc cấu hình quản lý tài nguyên từ file `data/resource-policy.json`
    * Cấu hình này cho phép Provider quy định lượng tài nguyên được phép sử dụng để cấp phát máy ảo
    * Ví dụ, một Host có 32 GiB RAM và 500 GiB ổ đĩa không nhất thiết phải cung cấp toàn bộ tài nguyên đó cho hệ thống
      Cloud. Provider có thể dành lại một phần tài nguyên để phục vụ các hoạt động cá nhân.
    * Cung cấp hai chức năng chính: `load()` và `capacity()`

* `image.rs`: File này đóng vai trò trung gian giữa Agent và package `image`
    * Cung cấp các chức năng để Agent truy xuất, đồng bộ, kiểm tra và quản lý các Base Image được sử dụng trong quá
      trình tạo máy ảo

* `network.rs`: File này cung cấp các chức năng để Agent quản lý thông tin kết nối mạng của máy ảo
    * Đối với VirtualBox, Agent xác định Endpoint dựa trên NAT Port Forwarding
    * Đối với KVM, Agent xác định Endpoint dựa trên địa chỉ IP của Guest

#### Nguyên tắc thiết kế chính:

* **Abstraction – Trừu tượng hóa Hypervisor**: Package compute không phụ thuộc trực tiếp vào VirtualBox hoặc KVM mà thao
  tác
  thông qua giao diện Hypervisor
* **Separation of Concerns – Phân tách trách nhiệm**: Mỗi file rust đảm nhận một nhóm nghiệp vụ riêng biệt.
* **Admission Control – Kiểm soát cấp phát tài nguyên**: Trước khi tạo hoặc cập nhật máy ảo, Agent phải xác định Host
  còn đủ tài nguyên để đáp ứng yêu cầu hay không.
* **State Validation – Kiểm tra trạng thái**: Mỗi thao tác thay đổi máy ảo đều có các điều kiện riêng.
* **Data Persistence – Lưu trữ lâu dài**: Thông tin máy ảo được lưu trên hệ thống file thay vì chỉ tồn tại trong bộ nhớ
* **Concurrency Control – Kiểm soát truy cập đồng thời**: Agent sử dụng file `agent.lock` để đảm bảo chỉ một tiến trình
  Agent giữ quyền quản lý cùng một thư mục dữ liệu tại một thời điểm
* **Rollback – Khôi phục khi xảy ra lỗi**: Khi một thao tác cập nhật CPU hoặc RAM đã được thực hiện trên Hypervisor
  nhưng việc lưu metadata thất bại, Agent cố gắng đưa cấu hình máy ảo trở lại trạng thái trước đó

#### Ví dụ về luồng xử lý khởi động máy ảo

```mermaid
sequenceDiagram
    participant CLI
    participant Agent as Compute Agent
    participant Repo as Repository
    participant HV as Hypervisor

    CLI->>Agent: start(VM_ID)
    Agent->>Repo: find(VM_ID)
    Repo-->>Agent: VmRecord
    Note over Agent: Kiểm tra provisioning_complete
    Agent->>HV: state(VM_ID)
    HV-->>Agent: Stopped
    Note over Agent: Kiểm tra trạng thái hợp lệ
    Agent->>HV: start(VM_ID)
    HV-->>Agent: Success
    Agent-->>CLI: Success
```

### Package `host` – Thu thập thông tin máy chủ vật lý

Package host chịu trách nhiệm thu thập và cung cấp thông tin về máy tính đang chạy Provider Agent. Mỗi Provider có thể
sở hữu một máy tính với cấu hình phần cứng, hệ điều hành và nền tảng ảo hóa khác nhau. Do đó, trước khi sử dụng một máy
tính để cấp phát máy ảo, hệ thống cần biết máy tính đó có những tài nguyên gì

Package host giúp hệ thống trả lời các câu hỏi:

* Host đang sử dụng hệ điều hành nào?
* Host có bao nhiêu nhân CPU vật lý và CPU logic?
* Tổng dung lượng RAM là bao nhiêu? Hiện tại còn bao nhiêu RAM khả dụng?
* Ổ đĩa dùng để lưu trữ máy ảo còn bao nhiêu dung lượng?
* Nền tảng ảo hóa được Agent lựa chọn là gì?
* Host đã hoạt động trong bao lâu?

Cấu trúc package như sau: (Muốn biết chi tiết thì đi vào source của từng file mà đọc comment):

```text
src/host/
├── mod.rs
├── model.rs
├── service.rs
├── system.rs
├── cpu.rs
├── memory.rs
└── disk.rs
```

* `mod.rs`: File này đóng vai trò khai báo các module thành phần bên trong `host` và xác định những thành phần được
  phép sử dụng từ bên ngoài package.
* `model.rs`: File này định nghĩa cấu trúc `HostInfo`, đại diện cho tập hợp thông tin về máy tính đang chạy Agent tại
  thời điểm truy vấn
* `system.rs`: File này chịu trách nhiệm:
    * xác định các thông tin cơ bản về môi trường mà Agent đang hoạt động
    * xác định nền tảng ảo hóa tương ứng với hệ điều hành
* `cpu.rs`: File này chịu trách nhiệm thu thập thông tin về bộ xử lý của Host
* `memory.rs`: File này chịu trách nhiệm xác định tổng dung lượng RAM, dung lượng RAM đang sử dụng và dung lượng RAM khả
  dụng của Host
* `disk.rs`: File này chịu trách nhiệm xác định dung lượng của filesystem được sử dụng để lưu trữ dữ liệu máy ảo
* `service.rs`: File này điều phối các module thành phần để tạo ra một đối tượng `HostInfo` hoàn chỉnh.

#### Dữ liệu trả về (Example):

```json
{
  "hostname": "DESKTOP-PROVIDER",
  "os": "Windows 11",
  "kernel_version": "10.0.26100",
  "architecture": "x86_64",
  "uptime_seconds": 86400,
  "hypervisor": "VirtualBox",
  "cpu_model": "Intel Core i5",
  "cpu_cores": 8,
  "physical_cpu_cores": 4,
  "memory_total_mib": 16384,
  "memory_used_mib": 6144,
  "memory_available_mib": 10240,
  "disk_total_bytes": 536870912000,
  "disk_available_bytes": 322122547200
}
```

#### Các nguyên tắc thiết kế

* **Separation of Concerns**: Tách riêng logic thu thập System, CPU, RAM và Disk
* **Encapsulation**: Chỉ công khai `HostInfo` và `info()`
* **Cross-platform**: Sử dụng thư viện hỗ trợ Windows và Linux
* **Read-only**: Chỉ đọc thông tin, không thay đổi cấu hình Host
* **Error Handling**: Kiểm tra dữ liệu bắt buộc trước khi trả về kết quả
* **Data Serialization**: Hỗ trợ chuyển đổi thông tin Host thành JSON
* **Stateless**: Thu thập lại thông tin mỗi lần được gọi, không lưu lịch sử

### Package `storage` – Quản lý ổ đĩa ảo

Module `storage` chịu trách nhiệm chuẩn bị và quản lý các ổ đĩa ảo phục vụ quá trình cấp phát máy ảo trên
Provider Host.

Khi người dùng yêu cầu tạo một máy ảo, Agent không sử dụng trực tiếp Base Image làm ổ đĩa cho máy ảo đó. Thay vào đó,
package storage tạo một bản sao độc lập từ Base Image, mở rộng dung lượng theo yêu cầu và chuyển đổi sang định dạng phù
hợp với Hypervisor đang sử dụng.

Trên Linux, Agent giữ nguyên định dạng QCOW2. Trên Windows, Agent mở rộng disk ở định dạng QCOW2 trước rồi chuyển thành
VDI.

Sử dụng full copy thay vì backing file để các VM có thể hoạt động độc lập, kể cả khi base image bị xóa khỏi kho image.

Module đảm nhận các chức năng chính:

* Kiểm tra dung lượng lưu trữ khả dụng trên Host.
* Truy xuất thông tin của ổ đĩa ảo.
* Tạo bản sao độc lập từ Base Image.
* Mở rộng dung lượng ổ đĩa ảo.
* Chuyển đổi giữa định dạng QCOW2 và VDI.
* Kiểm tra ổ đĩa sau khi được tạo.
* Tính tỷ lệ chiếm dụng dung lượng vật lý của ổ đĩa ảo.

Cấu trúc package như sau: (Muốn biết chi tiết thì đi vào source của từng file mà đọc comment):

```text
src/storage/
├── mod.rs
├── model.rs
├── service.rs
├── capacity.rs
├── disk.rs
├── qemu.rs
└── tests.rs
```

* `mod.rs`: File này khai báo các thành phần bên trong package và xác định những chức năng được phép sử dụng từ bên
  ngoài
* `model.rs`: định nghĩa hai cấu trúc dữ liệu chính là `DiskFormat` và `DiskInfo`
* `service.rs`: Điều phối quá trình chuẩn bị ổ đĩa
* `capacity.rs`: chịu trách nhiệm tính toán dung lượng cần thiết để tạo ổ đĩa ảo và kiểm tra Host có đủ không gian lưu
  trữ hay không.
* `disk.rs`: Chứa các nghiệp vụ trực tiếp liên quan đến file ổ đĩa ảo: Sao chép, mở rộng, kiểm tra và chuyển đổi ổ đĩa
* `qemu.rs`: File này đóng vai trò trung gian giữa chương trình Rust và công cụ `qemu-img` được cài đặt trên Host

Ví dụ cấu trúc dữ liệu của Agent:

```text
data/
├── images/
│   └── ubuntu-24/
│       ├── image.qcow2
│       └── metadata.json
│
└── instances/
    ├── VM_UUID_1/
    │   ├── record.json
    │   ├── seed.iso
    │   └── disk.vdi
    │
    └── VM_UUID_2/
        ├── record.json
        ├── seed.iso
        └── disk.vdi
```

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

### Package `network` – Quản lý kết nối mạng của máy ảo

Package network chịu trách nhiệm quản lý thông tin và kết nối mạng của các máy ảo trên Provider Host.

Sau khi một máy ảo được cấp phát CPU, RAM và ổ đĩa, hệ thống cần cung cấp cơ chế để máy ảo có thể kết nối Internet, đồng
thời cho phép Agent truy cập các dịch vụ đang chạy bên trong máy ảo, chẳng hạn như SSH hoặc Prometheus Node Exporter.

Package network giải quyết những vấn đề này thông qua các chức năng:

* Chuẩn bị môi trường mạng NAT cho máy ảo.
* Thu thập thông tin kết nối mạng của máy ảo.
* Xác định địa chỉ IPv4 của Guest OS thông qua Hypervisor.
* Quản lý các quy tắc chuyển tiếp cổng TCP.
* Xác định địa chỉ kết nối đến dịch vụ bên trong máy ảo.
* Kiểm tra khả năng kết nối TCP.
* Tính toán tốc độ truyền và nhận dữ liệu mạng.

Package network không trực tiếp triển khai Virtual Switch, NAT, DHCP hay Network Interface. Thay vào đó, nó sử dụng
những chức năng mạng được cung cấp bởi Hypervisor và xây dựng một giao diện quản lý thống nhất cho Agent.

* Linux/KVM
    * KVM sử dụng mạng NAT do Libvirt quản lý.
    * Các VM được kết nối vào virtual bridge dùng chung, thường là `virbr0` đối với cấu hình mặc định.
    * Host thường có thể truy cập trực tiếp địa chỉ IP của VM trên mạng này, tùy theo routing và firewall.

    * Windows/VirtualBox:
        * VirtualBox sử dụng Per-VM NAT theo thiết kế Hypervisor hiện tại.
        * Mỗi VM có một NAT engine riêng và có thể sử dụng cùng địa chỉ IP nội bộ mà không xung đột. Để Host truy cập
          dịch
          vụ bên trong VM, có thể sử dụng Port Forwarding

Cấu trúc package như sau: (Muốn biết chi tiết thì đi vào source của từng file mà đọc comment):

* **mod.rs**: Định nghĩa giao diện công khai của package
* **model.rs**: Định nghĩa các cấu trúc dữ liệu mạng
* **service.rs**: Chuẩn bị mạng, truy vấn thông tin và xác định Endpoint
* **forwarding.rs**: Quản lý các quy tắc chuyển tiếp cổng
* **validation.rs**: Kiểm tra tính hợp lệ của cấu hình mạng
* **connectivity.rs**: Kiểm tra khả năng kết nối TCP
* **statistics.rs**: Tính toán tốc độ truyền và nhận dữ liệu
* **tests.rs**: Kiểm thử các nghiệp vụ mạng

Ví dụ kết quả từ máy ảo:

```json
{
  "vm_id": "b305211f-0e9e-4940-a3f5-7d512b9ce346",
  "hypervisor": "virtual_box",
  "state": "running",
  "mode": "nat",
  "guest_ipv4": [],
  "port_forwarding_supported": true,
  "port_forwards": [
    {
      "name": "metrics",
      "host_ip": "127.0.0.1",
      "host_port": 19101,
      "guest_port": 9100
    },
    {
      "name": "ssh",
      "host_ip": "127.0.0.1",
      "host_port": 2221,
      "guest_port": 22
    }
  ]
}
```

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

### Package `resource` – Quản lý và kiểm soát cấp phát tài nguyên

Package `resource` chịu trách nhiệm tính toán, quản lý và kiểm soát khả năng cấp phát tài nguyên cho các máy ảo.

Package này tập trung phần lớn các công thức tính toán liên quan đến năng lực cung cấp tài nguyên của hệ thống Cloud
Computing. Hệ thống không thể tùy ý sử dụng toàn bộ tài nguyên của Provider mà cần tuân theo những chính sách và giới
hạn nhất định.

Package resource giúp Agent trả lời các câu hỏi:

* Host có tổng cộng bao nhiêu tài nguyên?
* Provider cho phép hệ thống Cloud sử dụng bao nhiêu tài nguyên?
* Bao nhiêu tài nguyên đã được cam kết cấp phát cho các máy ảo?
* Host còn có thể cấp phát bao nhiêu tài nguyên?
* Yêu cầu tạo một máy ảo mới có được chấp nhận hay không?
* Host có thể cấp phát thêm tối đa bao nhiêu máy ảo cùng cấu hình?
* Máy ảo đang sử dụng bao nhiêu phần trăm tài nguyên được cấp phát?

Package resource không trực tiếp tạo máy ảo, không thay đổi cấu hình phần cứng và không tương tác trực tiếp với
Hypervisor. Nó chủ yếu thực hiện các phép tính và kiểm tra điều kiện nghiệp vụ dựa trên dữ liệu được cung cấp.

Cấu trúc package:

```text
src/resource/
├── mod.rs
├── model.rs
├── policy.rs
├── capacity.rs
├── allocation.rs
├── utilization.rs
├── service.rs
└── tests.rs
```

* **mod.rs**: khai báo các thành phần bên trong package và xác định những cấu trúc dữ liệu, function được phép sử dụng
  từ bên ngoài
* **model.rs**: Định nghĩa định nghĩa ba cấu trúc dữ liệu chính
    * *Resources*: Biểu diễn một tập hợp tài nguyên có thể được yêu cầu, cấp phát hoặc tổng hợp
    * *HostCapacity*: Biểu diễn năng lực tài nguyên ban đầu của Host làm cơ sở tính toán khả năng cấp phát
    * *ResourceStatus*: Biểu diễn trạng thái tổng hợp về khả năng cấp phát tài nguyên
* **policy.rs**: File này chịu trách nhiệm định nghĩa các quy tắc mà Agent phải tuân theo khi cấp phát tài nguyên cho
  máy ảo. Kiểu như là giới hạn tài nguyên
* **capacity.rs**: File này chịu trách nhiệm tính toán tổng tài nguyên mà Provider Host được phép cấp phát cho các máy
  ảo sau khi áp dụng Resource Policy
* **allocation.rs**: File này chịu trách nhiệm tổng hợp lượng tài nguyên đã cam kết cấp phát và xác định lượng tài
  nguyên còn lại
* **utilization.rs**: File này chịu trách nhiệm tính toán tỷ lệ sử dụng CPU và RAM của máy ảo
* **service.rs**: tổng hợp các chức năng từ policy, capacity và allocation để cung cấp các nghiệp vụ hoàn chỉnh
* **tests.rs**: Kiểm thử các phép tính và điều kiện nghiệp vụ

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

```text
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

#### Công thức 3: Công thức Storage Capacity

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

### Package `image` – Quản lý Base Image

Package `image` chịu trách nhiệm quản lý các bản mẫu hệ điều hành (Base Image) được sử dụng trong quá trình cấp phát máy
ảo trên Provider Host

Thay vì phải cài đặt hệ điều hành từ đầu mỗi khi tạo một máy ảo, Agent sử dụng các bản mẫu hệ điều hành đã được chuẩn bị
sẵn. Những bản mẫu này được lưu trữ trên File Server tập trung và được đồng bộ xuống từng Provider Host.

các chức năng chính:

* Đồng bộ Base Image từ File Server.
* Lựa chọn định dạng Image phù hợp với hệ điều hành của Host.
* Kiểm tra tính hợp lệ của Image.
* Xác minh tính toàn vẹn bằng thuật toán SHA-256.
* Chuẩn hóa Image về định dạng QCOW2.
* Lưu trữ và quản lý thông tin mô tả Image.
* Tìm kiếm, truy xuất, cập nhật và xóa Image.
* Cung cấp Base Image cho quá trình Provisioning.

#### Base Image là gì?

Base Image là một file ổ đĩa ảo chứa hệ điều hành đã được chuẩn bị trước và có thể chứa các phần mềm, dịch vụ hoặc cấu
hình cơ bản cần thiết.

Ví dụ, một Ubuntu Base Image có thể chứa:

* Ubuntu Operating System
* Linux Kernel
* System Libraries
* OpenSSH Server
* Cloud-init
* Basic Packages

Khi cần tạo một máy ảo, Agent chỉ cần sao chép Base Image, cấu hình tài nguyên và sử dụng Cloud-init để thiết lập các
thông tin riêng như hostname, SSH Public Key và phần mềm cần cài đặt

#### Cấu trúc package

```text
src/image/
├── mod.rs
├── model.rs
├── service.rs
├── repository.rs
├── sync.rs
├── importer.rs
├── validation.rs
├── checksum.rs
├── qemu.rs
└── tests.rs
```

* **mod.rs**: khai báo các thành phần bên trong package và xác định những cấu trúc dữ liệu, function được phép sử dụng
  từ bên ngoài
* **model.rs**: định nghĩa các cấu trúc dữ liệu được sử dụng xuyên suốt quá trình quản lý Base Image
* **service.rs**: Cung cấp các nghiệp vụ quản lý Image
* **repository.rs**: chịu trách nhiệm quản lý các Image đã được lưu trữ trên Provider Host
* **sync.rs**: chịu trách nhiệm tải các Base Image từ File Server về Provider Host
* **importer.rs**: chịu trách nhiệm biến một file Image nguồn thành một Base Image hoàn chỉnh được quản lý bởi
  Repository
* **validation.rs**: chịu trách nhiệm kiểm tra dữ liệu đầu vào và cấu trúc của file Image trước khi Agent sử dụng
* **checksum.rs**: chịu trách nhiệm tính toán và xác minh SHA-256 của Image.
* **qemu.rs**: Tương tác với công cụ qemu-img
* **tests.rs**: Kiểm thử các nghiệp vụ quản lý Image

### Package `cloudinit` – Tự động khởi tạo hệ điều hành máy ảo

package `cloudinit` chịu trách nhiệm tự động khởi tạo môi trường bên trong Virtual Machine sau khi VM được khởi động lần
đầu tiên.

Sau khi một máy ảo được tạo từ Base Image, hệ điều hành bên trong máy ảo vẫn cần được cấu hình để phù hợp với yêu cầu
của người dùng, chẳng hạn như đặt tên máy, cấp quyền truy cập SSH, cài đặt phần mềm, cấu hình mạng và mở rộng
filesystem.

Thay vì yêu cầu người dùng đăng nhập vào từng máy ảo để thực hiện các thao tác này, Agent sử dụng Cloud-init để tự động
hóa quá trình khởi tạo Guest OS.

#### Các chức năng chính:

* Thiết lập hostname cho máy ảo.
* Cung cấp UUID định danh instance.
* Cấu hình SSH Public Key.
* Vô hiệu hóa xác thực SSH bằng mật khẩu.
* Cấu hình mạng bên trong Guest OS.
* Tự động cài đặt các phần mềm được yêu cầu.
* Tự động cài đặt và khởi động Prometheus Node Exporter.
* Mở rộng root partition và root filesystem.
* Tạo file Seed ISO chứa toàn bộ cấu hình khởi tạo.

#### Cloud-init hoạt động như thế nào?

Ví dụ, người dùng yêu cầu tạo một máy ảo Ubuntu với hostname ubuntu-worker-01, cài đặt curl, htop và cho phép truy cập
bằng SSH Public Key.

Agent sẽ chuẩn bị hai thành phần độc lập:

* Ổ đĩa ảo chứa hệ điều hành
* Seed ISO chứa thông tin hướng dẫn cấu hình hệ điều hành

Khi máy ảo được khởi động, Cloud-init bên trong Guest OS đọc Seed ISO và tự động thực hiện các thao tác khởi tạo.

#### Cấu trúc package

```text
src/cloudinit/
├── mod.rs
├── model.rs
├── service.rs
├── metadata.rs
├── userdata.rs
├── network.rs
├── monitoring.rs
├── validation.rs
├── iso.rs
└── tests.rs
```

* **mod.rs**: Định nghĩa giao diện công khai
* **model.rs**: Định nghĩa mô hình dữ liệu cấu hình Guest OS
* **service.rs**: Điều phối quá trình sinh cấu hình và Seed ISO
* **metadata.rs**: Sinh thông tin định danh máy ảo
* **userdata.rs**: Sinh cấu hình khởi tạo hệ điều hành
* **network.rs**: Sinh cấu hình mạng bên trong Guest
* **monitoring.rs**: Chuẩn bị cấu hình cài đặt Node Exporter
* **validation.rs**: Kiểm tra tính hợp lệ của dữ liệu đầu vào
* **iso.rs**: Đóng gói cấu hình thành file ISO
* **tests.rs**: Kiểm thử các chức năng của package

#### Node Exporter là gì?

Node Exporter là thành phần cung cấp các Metrics liên quan đến hệ điều hành và tài nguyên của máy tính mà nó đang chạy
trên đó.

#### Seed ISO là gì?

Seed ISO là một file ISO nhỏ chứa dữ liệu khởi tạo hệ điều hành, không phải một bộ cài đặt hệ điều hành.

### Package `provisioning` – Điều phối quá trình cấp phát máy ảo

Package provisioning chịu trách nhiệm điều phối toàn bộ quá trình tạo một máy ảo mới trên Provider Host.

Để tạo một máy ảo hoàn chỉnh, Agent cần thực hiện nhiều công việc khác nhau, chẳng hạn như kiểm tra tài nguyên, lựa chọn
Base Image, chuẩn bị ổ đĩa ảo, tạo cấu hình Cloud-init, thiết lập kết nối mạng và đăng ký máy ảo với Hypervisor.

Thay vì để từng package hoạt động độc lập, package provisioning kết nối các package lại với nhau và tổ chức chúng thành
một quy trình cấp phát thống nhất.

#### Các chức năng chính

* Sinh UUID định danh máy ảo.
* Kiểm tra tính hợp lệ của yêu cầu tạo máy ảo.
* Kiểm tra khả năng cấp phát tài nguyên của Host.
* Xác minh tính toàn vẹn của Base Image.
* Chuẩn bị môi trường mạng.
* Điều phối quá trình tạo Seed ISO và ổ đĩa ảo.
* Đăng ký máy ảo với Hypervisor.
* Thiết lập Port Forwarding.
* Lưu thông tin cấu hình máy ảo.
* Thu hồi và dọn dẹp các tài nguyên đã tạo nếu quá trình cấp phát thất bại.

#### Cấu trúc package

```text
src/provisioning/
├── mod.rs
├── service.rs
├── validation.rs
├── rollback.rs
└── tests.rs
```

* **mod.rs**" Định nghĩa giao diện công khai của package
* **service.rs**" Điều phối toàn bộ quá trình tạo máy ảo
* **validation.rs**" Kiểm tra điều kiện và chuẩn bị cấu hình cấp phát
* **rollback.rs**" Thu hồi tài nguyên khi quá trình cấp phát thất bại
* **tests.rs**" Unit test

## Các tùy chỉnh cài đặt khi khởi động

### Cấu hình Agent

Các cài đặt này có thể tùy chỉnh trong file `agent.json`

Ví dụ file đầy đủ:
```json
{
    "data_dir": "E:/CloudCockpit/data",
    "vbox_manage": null,
    "qemu_img": null,
    "iso_generator": null,
    "image_server": "https://images.example.com",
    "control_plane_url": null,
    "prometheus_url": "http://127.0.0.1:9090/api/v1/write",
    "monitoring_golden_images": [
        "debian-13-golden"
    ],
    "guest_prometheus_url": "http://10.0.2.2:9090/api/v1/write",
    "guest_allow_host_loopback": true
}
```

#### Đường dẫn lưu dữ liệu

* Thuộc tính `data_dir`
* Mô tả: Đường dẫn đến thư mục chứa toàn bộ dữ liệu do Agent quản lý, bao gồm Base Image, ổ đĩa máy ảo, Seed ISO, thông
  tin quản lý VM và các file trạng thái. Người dùng có thể lựa chọn ổ đĩa có dung lượng lớn để lưu trữ.
* Ví dụ: `"data_dir": "E:/CloudCockpit/data"`

#### Đường dẫn VBoxManage

* Thuộc tính: `vbox_manage`
* Mô tả: Đường dẫn đến chương trình VBoxManage.exe, được Agent sử dụng để tạo, cấu hình, khởi động, dừng và xóa VM trên
  VirtualBox. Nếu đặt giá trị null, Agent sẽ tự động tìm kiếm công cụ tương ứng.
* Ví dụ: `"vbox_manage": "C:/Program Files/Oracle/VirtualBox/VBoxManage.exe"`

#### Đường dẫn QEMU Image tool

* Thuộc tính: `qemu_img`
* Mô tả: Đường dẫn đến chương trình qemu-img, được sử dụng để kiểm tra, sao chép, chuyển đổi định dạng và thay đổi dung
  lượng ổ đĩa ảo. Nếu đặt giá trị null, Agent sẽ tự động tìm kiếm công cụ tương ứng.
* Ví dụ: `"qemu_img": "C:/Program Files/qemu/qemu-img.exe"`

#### Đường dẫn công cụ tạo ISO (Seed ISO của chức năng Cloudinit)

* Thuộc tính: `iso_generator`
* Mô tả: Đường dẫn đến công cụ tạo file ISO chứa cấu hình Cloud-init. Trên Windows sử dụng oscdimg, trên Linux sử dụng
  `xoriso`
* Ví dụ: `"iso_generator": "A:\\ADK\\Assessment and Deployment Kit\\Deployment Tools\\amd64\\Oscdimg\\oscdimg.exe"`

#### Địa chỉ File Server

* Thuộc tính: `image_server`
* Mô tả: Địa chỉ File Server trung tâm chứa danh mục và các file Base Image. Agent sử dụng địa chỉ này để đồng bộ Image
  về máy tính cá nhân.
* Ví dụ: `"image_server": "https://images.example.com"`

#### Địa chỉ Control Plane (Cloud Cockpit)

* Thuộc tính: `control_plane_url`
* Mô tả: Địa chỉ máy chủ quản lý trung tâm Cloud Cockpit. Agent sử dụng để đăng ký Provider, gửi Heartbeat và phục vụ
  các nghiệp vụ quản lý từ xa.
* Ví dụ: `"control_plane_url": "https://cockpit.example.com"`

#### Endpoint nhận Metric của Prometheus

* Thuộc tính: `prometheus_url`
* Mô tả: Endpoint Remote Write mà Rust Agent sử dụng để gửi Metrics của máy tính vật lý, bao gồm CPU, RAM, Disk, Network
  và tài nguyên đã cấp phát.
* Ví dụ: `"prometheus_url": "http://127.0.0.1:9090/api/v1/write"`

#### Danh sách Golden Image hỗ trợ chức năng monitoring

* Thuộc tính: `monitoring_golden_images`
* Mô tả: Danh sách ID của những Image đã được cài đặt sẵn Node Exporter và Grafana Alloy. Agent dựa vào danh sách này để
  bỏ qua bước cài đặt Monitoring Tools và tự động cấu hình Alloy khi tạo VM.
* Ví dụ: `"monitoring_golden_images": ["debian-13-golden", "ubuntu-24-golden"]`

#### Endpoint nhận Metric của các VM đến Prometheus

* Thuộc tính: `guest_prometheus_url`
* Mô tả: Endpoint Remote Write mà Grafana Alloy bên trong mỗi VM sử dụng để gửi Metrics trực tiếp đến Prometheus.
* Ví dụ: `"guest_prometheus_url": "http://10.0.2.2:9090/api/v1/write"`

#### Cho phép VM truy cập loopback (mạng localhost) của Host

* Thuộc tính: `guest_allow_host_loopback`
* Mô tả: Cho phép VM VirtualBox truy cập các dịch vụ trên loopback của Host thông qua NAT. Chỉ nên bật khi kiểm thử cục
  bộ.
* Ví dụ: `"guest_allow_host_loopback": true`

### Chính sách tài nguyên

File cấu hình chính sách tài nguyên mà người dùng muốn đóng góp cho Cloud Cockpit.
Các cài đặt này có thể tùy chỉnh trong file `resource-policy.json`
Ví dụ file đầy đủ:
```json
{
    "storage_pool_gib": 200,
    "policy": {
        "cpu_overcommit": 2,
        "reserved_logical_cpus": 4,
        "reserved_memory_mib": 4096,
        "reserved_disk_gib": 20,
        "min_memory_mib": 1024
    }
}
```

#### Dung lượng ổ đĩa đóng góp

* Thuộc tính: `storage_pool_gib`
* Mô tả: Tổng dung lượng ổ đĩa mà người dùng cho phép Agent sử dụng để cấp phát ổ đĩa ảo cho các VM.
* Ví dụ: `"storage_pool_gib": 200`

#### Hệ số cấp phát vượt số CPU logic

* Thuộc tính: `cpu_overcommit`
* Mô tả: Hệ số cho phép tổng số vCPU cấp phát cho VM vượt quá số CPU logic có thể sử dụng. Mặc định là 1, giá trị tối
  thiểu là 1.
* Ví dụ: `"cpu_overcommit": 2`

#### Số CPU dành riêng cho Host

* Thuộc tính: `reserved_logical_cpus`
* Mô tả: Số CPU logic được loại khỏi tổng tài nguyên có thể cấp phát cho VM nhằm dành tài nguyên cho Host. Mặc định là
  `0`.
* Ví dụ: `"reserved_logical_cpus": 4`

#### Dung lượng RAM dành riêng cho Host

* Thuộc tính: `reserved_memory_mib`
* Mô tả: Số CPU logic được loại khỏi tổng tài nguyên có thể cấp phát cho VM nhằm dành tài nguyên cho Host. Mặc định là
  `0`.
* Ví dụ: `"reserved_logical_cpus": 4`

#### Dung lượng dự trữ trong Storage Pool

* Thuộc tính: `reserved_disk_gib`
* Mô tả: Dung lượng dự trữ bên trong Storage Pool, không được đưa vào cấp phát cho VM. Mặc định là 0 GiB.
* Ví dụ: `"reserved_disk_gib": 20`

#### RAM tối thiểu của mỗi VM

* Thuộc tính: `min_memory_mib`
* Mô tả: Dung lượng RAM tối thiểu mà mỗi VM phải được cấp phát. Agent từ chối yêu cầu tạo VM nếu RAM yêu cầu nhỏ hơn giá
  trị này. Mặc định là 512 MiB.
* Ví dụ: `"min_memory_mib": 1024`
