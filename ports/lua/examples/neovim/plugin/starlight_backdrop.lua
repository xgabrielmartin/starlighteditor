-- :Backdrop            toggle the sky
-- :Backdrop on|off
-- :Backdrop 1-7         show Starlight 1..7
-- :Backdrop intensity N  /  :Backdrop speed N
vim.api.nvim_create_user_command("Backdrop", function(o)
  local sb = require("starlight_backdrop")
  local a = o.fargs
  if #a == 0 then return sb.toggle() end
  if a[1] == "on" then return sb.start() end
  if a[1] == "off" then return sb.stop() end
  local sky = tonumber(a[1])
  if sky and sky >= 1 and sky <= 7 then
    sb.setup({ sky = sky })
  elseif a[1] == "intensity" or a[1] == "speed" then
    sb.setup({ [a[1]] = tonumber(a[2] or "") or sb.config[a[1]] })
  else
    return vim.notify("Backdrop: on, off, 1-7, intensity N, speed N", vim.log.levels.WARN)
  end
  sb.start()
end, {
  nargs = "*",
  complete = function() return { "on", "off", "1", "2", "3", "4", "5", "6", "7", "intensity", "speed" } end,
})
