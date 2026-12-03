## Luồng Agent đăng kí với Control Plane

```mermaid
sequenceDiagram
    autonumber

    participant A as Provider Agent
    participant C as Control Plane
    participant D as Database
    participant F as File Server

    A->>A: Bootstrap and Initialize
    A->>A: Collect Host and Resource Information

    alt First Registration
        A->>C: Registration Request
        C->>D: Validate Enrollment Token
        C->>D: Create Provider Record
        C-->>A: Provider ID and Credential
        A->>A: Save Identity
    else Already Registered
        A->>C: Authentication Request
        C->>D: Validate Provider Identity
        C-->>A: Authentication Accepted
    end

    A->>C: Establish Session
    C-->>A: Session ID

    par Heartbeat
        loop Every 10 seconds
            A->>C: Heartbeat
            C-->>A: ACK
        end
    and Initialization
        A->>F: Synchronize Base Images
        F-->>A: Base Images
        A->>C: Synchronize Inventory
        C->>D: Update Provider Information
        A->>C: Report Ready Status
    and Operation after Ready
        loop While Agent is running
            A->>C: Poll Commands
            C-->>A: Pending Command or Empty
            opt Command available
                A->>A: Execute Command
                A->>C: Report Result
            end
        end
    end
```