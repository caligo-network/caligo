#![doc = include_str!("../README.md")]
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::net::{SocketAddrAny, getsockname};
use rustix::process::{Resource, getrlimit};
use rustix::time::{ClockId, Timespec, clock_gettime};
use std::net::UdpSocket;

pub fn boottime() -> Timespec {
    clock_gettime(ClockId::Boottime)
}

pub fn readable(socket: &UdpSocket, timeout: &Timespec) -> Result<bool, Errno> {
    let mut fds = [PollFd::new(socket, PollFlags::IN)];
    Ok(poll(&mut fds, Some(timeout))? > 0)
}

pub fn local(socket: &UdpSocket) -> Result<SocketAddrAny, Errno> {
    getsockname(socket)
}

pub fn core_limit() -> Option<u64> {
    getrlimit(Resource::Core).current
}
