# Independent synthetic check with each animal generated explicitly.
# The common loss removes the same rows from all three measurements.
set.seed(1845)
B <- 100000L
draw <- function() {
  x <- matrix(rnorm(23*3),23)*sqrt(50)+rnorm(23)*sqrt(50)
  x[runif(23)>=.1,,drop=FALSE]
}
result <- replicate(B,{
  a <- draw()
  b <- sweep(draw(),2,c(10,12.1,10.8),"+")
  if(min(nrow(a),nrow(b))<2) return(FALSE)
  all(vapply(1:3,function(i) t.test(a[,i],b[,i])$p.value<=.05,TRUE))
})
cat("All three",sum(result),mean(result),sd(result)/sqrt(B),"\n")
stopifnot(abs(mean(result)-.81315)<3*sqrt(mean(result)*(1-mean(result))*(1/B+1/20000)))
