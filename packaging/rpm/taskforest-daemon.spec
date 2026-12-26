# taskforest-daemon service RPM spec.
%global __os_install_post %{nil}
AutoReq: no
AutoProv: no

Name:       taskforest-daemon
Version:    %{version}
Release:    1%{?dist}
Summary:    Background telemetry and persistence daemon for TaskForest
License:    Apache-2.0
URL:        https://github.com/YellowWhiteBlackCat/TaskForest
Source0:    taskforest-tree.tar.gz

Requires:   polkit

%description
TaskForest daemon runs as a continuous system service (systemd) providing
7x24 background telemetry persistence and IPC metric streaming for TaskForest
NSH product surfaces (TaskForest-N and TaskForest-T).

%prep

%build

%install
mkdir -p %{buildroot}
tar -xf %{SOURCE0} -C %{buildroot}

%files
%defattr(-,root,root,-)
/usr/bin/taskforest-daemon
/usr/lib/systemd/system/taskforest-daemon.service
/usr/lib/systemd/user/taskforest-daemon.service
